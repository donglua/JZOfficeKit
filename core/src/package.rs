use crate::limits::{image_pixel_count, LimitError, LimitKind, ParseLimits};
use crate::xml::{self, Node};
use crate::{Error, Result};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use zip::ZipArchive;

/// 图片像素计量时读取的文件头前缀上限。已支持格式的尺寸字段都位于
/// 前 64 KiB 内（JPEG 需跳过若干标记段，放宽到 1 MiB 兜底）。
#[cfg_attr(
    not(any(feature = "docx", feature = "xlsx", feature = "pptx")),
    allow(dead_code)
)]
const IMAGE_HEADER_PREFIX: usize = 1024 * 1024;

trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

pub struct Package {
    archive: ZipArchive<Box<dyn ReadSeek>>,
    read_bytes: u64,
    limits: ParseLimits,
    image_pixels: u64,
    #[cfg_attr(
        not(any(feature = "docx", feature = "xlsx", feature = "pptx")),
        allow(dead_code)
    )]
    counted_images: HashSet<String>,
}

impl Package {
    pub fn new(reader: impl Read + Seek + Send + 'static) -> Result<Self> {
        Self::new_with_limits(reader, ParseLimits::default())
    }

    /// 以指定限额打开包：先校验输入字节数，再按中央目录累计解压总量，
    /// 任一超限都在读取任何部件之前以类型化错误失败。
    pub fn new_with_limits(
        mut reader: impl Read + Seek + Send + 'static,
        limits: ParseLimits,
    ) -> Result<Self> {
        let length = reader.seek(SeekFrom::End(0))?;
        if length > limits.max_input_bytes {
            return Err(
                LimitError::new(LimitKind::InputBytes, limits.max_input_bytes, length).into(),
            );
        }
        let count = crate::zip_directory::entry_count(&mut reader, length)?;
        reader.seek(SeekFrom::Start(0))?;
        let mut archive = ZipArchive::new(Box::new(reader) as Box<dyn ReadSeek>)?;
        if archive.len() != count {
            return Err(Error::Invalid("Duplicate package entry"));
        }
        let mut expanded = 0_u64;
        for i in 0..archive.len() {
            let entry = archive.by_index(i)?;
            expanded = expanded.saturating_add(entry.size());
            if expanded > limits.max_expanded_bytes {
                return Err(LimitError::new(
                    LimitKind::ExpandedBytes,
                    limits.max_expanded_bytes,
                    expanded,
                )
                .into());
            }
        }
        Ok(Self {
            archive,
            read_bytes: 0,
            limits,
            image_pixels: 0,
            counted_images: HashSet::new(),
        })
    }

    /// 本包生效的解析限额
    pub fn limits(&self) -> ParseLimits {
        self.limits
    }

    /// 登记一个被文档引用的图片部件：按文件头累计其像素数（同一部件只计一次），
    /// 超过 [`ParseLimits::max_image_pixels`] 时把错误暂存，待解析收尾由
    /// `check_image_pixels` 统一抛出——图形解析路径多处只能返回 `Option`，
    /// 无法即时传播错误，延迟抛出可避免超限被静默吞掉。
    #[cfg_attr(
        not(any(feature = "docx", feature = "xlsx", feature = "pptx")),
        allow(dead_code)
    )]
    pub(crate) fn note_image_part(&mut self, part: &str) {
        if !self.counted_images.insert(part.to_owned()) || !self.has(part) {
            return;
        }
        let Ok(header) = self.read_prefix(part, IMAGE_HEADER_PREFIX) else {
            return;
        };
        if let Some(pixels) = image_pixel_count(&header) {
            self.image_pixels = self.image_pixels.saturating_add(pixels);
        }
    }

    /// 图片像素总量超限时返回类型化错误（由 `parse_package` 在解析收尾调用）
    pub(crate) fn check_image_pixels(&self) -> Result<()> {
        if self.image_pixels > self.limits.max_image_pixels {
            return Err(LimitError::new(
                LimitKind::ImagePixels,
                self.limits.max_image_pixels,
                self.image_pixels,
            )
            .into());
        }
        Ok(())
    }

    /// 只读取部件的前 `max` 字节（用于文件头识别，不计入读取预算）
    #[cfg_attr(
        not(any(feature = "docx", feature = "xlsx", feature = "pptx")),
        allow(dead_code)
    )]
    fn read_prefix(&mut self, part: &str, max: usize) -> Result<Vec<u8>> {
        let entry = self.archive.by_name(part)?;
        let mut bytes = Vec::new();
        entry.take(max as u64).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    pub fn has(&self, part: &str) -> bool {
        self.archive.index_for_name(part).is_some()
    }

    pub(crate) fn xml(&mut self, part: &str) -> Result<Node> {
        let bytes = self.read(part, 4 * 1024 * 1024)?;
        xml::parse(bytes)
    }

    pub(crate) fn optional_xml(&mut self, part: &str) -> Result<Option<Node>> {
        if self.has(part) {
            self.xml(part).map(Some)
        } else {
            Ok(None)
        }
    }

    pub fn read(&mut self, part: &str, limit: u64) -> Result<Vec<u8>> {
        if !self.has(part) {
            return Err(Error::MissingPart(part.to_owned()));
        }
        let entry = self.archive.by_name(part)?;
        if entry.size() > limit {
            return Err(Error::Limit("Package part is too large"));
        }
        let mut bytes = Vec::new();
        entry.take(limit + 1).read_to_end(&mut bytes)?;
        let length =
            u64::try_from(bytes.len()).map_err(|_| Error::Limit("Package part is too large"))?;
        if length > limit {
            return Err(Error::Limit("Package part is too large"));
        }
        self.read_bytes += length;
        if self.read_bytes > self.limits.max_expanded_bytes {
            return Err(LimitError::new(
                LimitKind::ExpandedBytes,
                self.limits.max_expanded_bytes,
                self.read_bytes,
            )
            .into());
        }
        Ok(bytes)
    }

    fn relation_nodes(&mut self, source: &str) -> Result<Option<Node>> {
        let (dir, name) = source
            .rsplit_once('/')
            .map_or(("", source), |(d, n)| (d, n));
        let path = if dir.is_empty() {
            format!("_rels/{name}.rels")
        } else {
            format!("{dir}/_rels/{name}.rels")
        };
        self.optional_xml(&path)
    }

    pub fn relationships(&mut self, source: &str) -> Result<HashMap<String, String>> {
        let mut result = HashMap::new();
        if let Some(root) = self.relation_nodes(source)? {
            for node in root.named("Relationship") {
                if !node.attr("TargetMode").eq_ignore_ascii_case("External") {
                    result.insert(
                        node.attr("Id").to_owned(),
                        resolve(source, node.attr("Target"))?,
                    );
                }
            }
        }
        Ok(result)
    }

    /// 读取 `TargetMode="External"` 的外部关系（超链接），仅放行 `http://`、`https://`、`mailto:` 白名单协议。
    pub fn external_relationships(&mut self, source: &str) -> Result<HashMap<String, String>> {
        let mut result = HashMap::new();
        if let Some(root) = self.relation_nodes(source)? {
            for node in root.named("Relationship") {
                if node.attr("TargetMode").eq_ignore_ascii_case("External") {
                    if let Some(url) = sanitize_external_url(node.attr("Target")) {
                        result.insert(node.attr("Id").to_owned(), url);
                    }
                }
            }
        }
        Ok(result)
    }

    pub fn related_by_type(&mut self, source: &str, kind: &str) -> Result<Option<String>> {
        let suffix = format!("/{kind}");
        if let Some(root) = self.relation_nodes(source)? {
            for node in root.named("Relationship") {
                if node.attr("Type").ends_with(&suffix)
                    && !node.attr("TargetMode").eq_ignore_ascii_case("External")
                {
                    return resolve(source, node.attr("Target")).map(Some);
                }
            }
        }
        Ok(None)
    }
}

fn resolve(source: &str, target: &str) -> Result<String> {
    if target.contains([':', '\\', '?', '#', '\0']) || target.starts_with("//") {
        return Err(Error::Invalid("Invalid internal package relationship"));
    }
    let mut decoded = Vec::new();
    let mut bytes = target.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let first = bytes.next().and_then(|b| char::from(b).to_digit(16));
            let second = bytes.next().and_then(|b| char::from(b).to_digit(16));
            match (first, second) {
                (Some(a), Some(b)) => decoded.push(
                    u8::try_from(a * 16 + b).map_err(|_| Error::Invalid("Invalid escaped path"))?,
                ),
                _ => return Err(Error::Invalid("Invalid escaped path")),
            }
        } else {
            decoded.push(byte);
        }
    }
    let target =
        String::from_utf8(decoded).map_err(|_| Error::Invalid("Invalid relationship encoding"))?;
    if target.contains([':', '\\', '?', '#', '\0']) {
        return Err(Error::Invalid("Invalid escaped relationship"));
    }
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        source
            .rsplit_once('/')
            .map_or(Vec::new(), |(dir, _)| dir.split('/').collect())
    };
    for part in target.split('/') {
        match part {
            "" | "." => (),
            ".." => {
                parts
                    .pop()
                    .ok_or(Error::Invalid("Relationship escapes package root"))?;
            }
            value => parts.push(value),
        }
    }
    if parts.is_empty() {
        return Err(Error::Invalid("Empty package target"));
    }
    Ok(parts.join("/"))
}

const MAX_EXTERNAL_URL_BYTES: usize = 2048;

/// 外部超链接安全白名单校验：仅允许 `http://`、`https://`、`mailto:`，拦截控制字符与超长 URL。
pub(crate) fn sanitize_external_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_EXTERNAL_URL_BYTES
        || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .or_else(|| lower.strip_prefix("mailto:"))?;
    if rest.trim().is_empty() {
        return None;
    }
    Some(trimmed.to_owned())
}
