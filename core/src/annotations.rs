// Donglu Huang (donglua)
//! 批注 sidecar：批注数据独立于原文档存储，原文件始终只读。
//!
//! 一份文档的全部批注保存在一个 JSON sidecar 中（见 [`AnnotationSidecar`]），
//! 格式带 `schema_version` 并内置版本迁移链：旧版自动迁移到当前版，
//! 高于当前版的未知版本明确报错，不静默吞数据。
//!
//! DOCX 锚点复用 [`crate::model::SearchMatch`] 的语义定位契约（区域 + 块序号 +
//! 段落序号 + UTF-16 码元区间），并额外保存引用原文片段、片段指纹与前后文：
//! 文档被编辑后先按原定位校验，再按引用原文全局重定位（[`relocate_docx_anchor`]），
//! 找不到或多义时返回 [`RelocationStatus::Orphaned`]，不猜测错位。

use crate::model::{Document, Kind, SearchMatch, TextRegion};
use crate::search::SearchIndex;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 当前 sidecar schema 版本。格式变更时递增，并为每个旧版本补一段迁移。
pub const SIDECAR_SCHEMA_VERSION: u32 = 1;

/// 引用原文前后各保留的上下文字符数，用于重定位时消歧同段重复文本。
const CONTEXT_CHARS: usize = 32;

/// 批注类型：高亮（可不带正文）或文字批注。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationKind {
    Highlight,
    Comment,
}

/// 批注处理状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationStatus {
    Open,
    Resolved,
}

/// 批注的一条回复。本批只落一层回复的数据结构，嵌套回复不在本批范围。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub id: String,
    pub author: String,
    /// RFC 3339 时间字符串，由调用方提供（core 不读取系统时钟）。
    pub created_at: String,
    pub modified_at: String,
    pub body: String,
    /// 软删标记：为 `true` 时保留占位，不出现在有效回复中。
    #[serde(default)]
    pub deleted: bool,
}

/// DOCX 文本区域，与 [`TextRegion`] 一一对应；sidecar 格式自带枚举，
/// 避免跨平台 JSON 协议的序列化命名渗入存储格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnchorRegion {
    Header,
    Body,
    Footer,
}

impl From<TextRegion> for AnchorRegion {
    fn from(region: TextRegion) -> Self {
        match region {
            TextRegion::Header => Self::Header,
            TextRegion::Body => Self::Body,
            TextRegion::Footer => Self::Footer,
        }
    }
}

impl From<AnchorRegion> for TextRegion {
    fn from(region: AnchorRegion) -> Self {
        match region {
            AnchorRegion::Header => TextRegion::Header,
            AnchorRegion::Body => TextRegion::Body,
            AnchorRegion::Footer => TextRegion::Footer,
        }
    }
}

/// 结构化定位：与 [`SearchMatch`] 同字段同语义，锚点与检索命中共用一套坐标。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructuredLocator {
    pub page_index: u32,
    pub element_index: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<AnchorRegion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_index: Option<u32>,
    pub paragraph_index: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
}

impl From<&SearchMatch> for StructuredLocator {
    fn from(hit: &SearchMatch) -> Self {
        Self {
            page_index: hit.page_index,
            element_index: hit.element_index,
            region: hit.region.map(AnchorRegion::from),
            block_index: hit.block_index,
            paragraph_index: hit.paragraph_index,
            row: hit.row,
            column: hit.column,
        }
    }
}

/// 结构化定位预留扩展：为后续 xlsx / pptx / pdf 锚点与编辑线预留的字段，
/// 本批只定义结构、语义可空，不参与 DOCX 定位计算。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LocatorExtension {
    /// 部件路径（如 `word/document.xml`、幻灯片或工作表部件），预留给包内定位。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_uri: Option<String>,
    /// 工作表名（xlsx 锚点预留）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet_name: Option<String>,
    /// 几何页序号（pdf 锚点预留）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_index: Option<u32>,
    /// 几何矩形 `[x, y, width, height]`（point，几何锚预留）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect: Option<[f32; 4]>,
}

impl LocatorExtension {
    pub fn is_empty(&self) -> bool {
        self.part_uri.is_none()
            && self.sheet_name.is_none()
            && self.page_index.is_none()
            && self.rect.is_none()
    }
}

/// 文档锚点。按文档格式分变体；本批只实现 DOCX，其余格式在后续批次补变体，
/// 旧 sidecar 反序列化不受影响。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "format", rename_all = "snake_case")]
pub enum Anchor {
    Docx(DocxAnchor),
}

/// DOCX 批注锚点：语义定位 + 引用原文双保险。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocxAnchor {
    /// 段落定位（与 SearchMatch 同口径）。
    pub locator: StructuredLocator,
    /// 引用区间在渲染段落文本中的起始 UTF-16 码元偏移（包含）。
    pub start_char: u32,
    /// 引用区间结束 UTF-16 码元偏移（不包含）。
    pub end_char: u32,
    /// 引用原文片段，重定位时按此文本全局搜索。
    pub quoted_text: String,
    /// 引用原文的 FNV-1a 64 位指纹（十六进制），用于快速核对片段完整性。
    pub quote_hash: String,
    /// 引用前文上下文（至多 [`CONTEXT_CHARS`] 个字符），重定位消歧用。
    #[serde(default)]
    pub prefix: String,
    /// 引用后文上下文，语义同上。
    #[serde(default)]
    pub suffix: String,
    /// 结构化定位预留扩展，本批恒为空。
    #[serde(default, skip_serializing_if = "LocatorExtension::is_empty")]
    pub ext: LocatorExtension,
}

impl DocxAnchor {
    /// 在已解析文档上捕获锚点：按定位取出段落文本，校验字符区间后
    /// 摘录引用原文、指纹与前后文。定位不到段落或区间越界时报错。
    pub fn capture(
        document: &Document,
        locator: &StructuredLocator,
        start_char: u32,
        end_char: u32,
    ) -> Result<Self> {
        let text = paragraph_text(document, locator).ok_or_else(|| {
            Error::InvalidAnnotation(format!("anchor paragraph not found: {locator:?}"))
        })?;
        Self::from_paragraph_text(locator.clone(), &text, start_char, end_char)
    }

    /// 以已知段落文本构建锚点，供调用方已持有渲染文本时使用。
    pub fn from_paragraph_text(
        locator: StructuredLocator,
        paragraph_text: &str,
        start_char: u32,
        end_char: u32,
    ) -> Result<Self> {
        if end_char <= start_char {
            return Err(Error::InvalidAnnotation(format!(
                "anchor range is empty or reversed: {start_char}..{end_char}"
            )));
        }
        let (start_byte, end_byte) =
            utf16_range_to_byte_range(paragraph_text, start_char, end_char).ok_or_else(|| {
                Error::InvalidAnnotation(format!(
                    "anchor range {start_char}..{end_char} is out of paragraph bounds"
                ))
            })?;
        Ok(build_anchor(locator, paragraph_text, start_byte, end_byte))
    }
}

/// 一条批注。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    pub id: String,
    pub author: String,
    /// RFC 3339 时间字符串，由调用方提供。
    pub created_at: String,
    pub modified_at: String,
    pub kind: AnnotationKind,
    /// 批注正文；高亮类型可为空字符串。
    pub body: String,
    #[serde(default = "default_status")]
    pub status: AnnotationStatus,
    /// 软删标记：为 `true` 时保留数据占位，不出现在有效批注中。
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub replies: Vec<Reply>,
    /// 锚点；整文档级批注（无具体指向）时为 `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor>,
}

fn default_status() -> AnnotationStatus {
    AnnotationStatus::Open
}

impl Annotation {
    /// 追加一条回复（本批只支持一层）。
    pub fn add_reply(&mut self, reply: Reply) {
        self.replies.push(reply);
    }

    /// 未被软删的回复。
    pub fn active_replies(&self) -> impl Iterator<Item = &Reply> {
        self.replies.iter().filter(|reply| !reply.deleted)
    }
}

/// 一份文档的全部批注（sidecar 文件根结构）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnnotationSidecar {
    pub schema_version: u32,
    /// 关联文档的文件名（仅作标识，不参与定位）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_name: Option<String>,
    #[serde(default)]
    pub annotations: Vec<Annotation>,
}

impl AnnotationSidecar {
    pub fn new(document_name: Option<String>) -> Self {
        Self {
            schema_version: SIDECAR_SCHEMA_VERSION,
            document_name,
            annotations: Vec::new(),
        }
    }

    /// 从 JSON 文本读取 sidecar：旧 schema 自动迁移，未知高版本明确报错。
    pub fn from_json(text: &str) -> Result<Self> {
        let value: serde_json::Value = serde_json::from_str(text)?;
        let migrated = migrate_to_current(value)?;
        let sidecar: Self = serde_json::from_value(migrated)?;
        Ok(sidecar)
    }

    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn load_path(path: &Path) -> Result<Self> {
        Self::from_json(&std::fs::read_to_string(path)?)
    }

    /// 写回 sidecar：先写同目录临时文件再重命名，避免中途失败留下半截文件。
    pub fn save_path(&self, path: &Path) -> Result<()> {
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, self.to_json()?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn add(&mut self, annotation: Annotation) {
        self.annotations.push(annotation);
    }

    pub fn get(&self, id: &str) -> Option<&Annotation> {
        self.annotations.iter().find(|item| item.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Annotation> {
        self.annotations.iter_mut().find(|item| item.id == id)
    }

    /// 未被软删的批注。
    pub fn active(&self) -> impl Iterator<Item = &Annotation> {
        self.annotations.iter().filter(|item| !item.deleted)
    }
}

/// 把任意旧版 sidecar JSON 迁移到当前 schema。缺 `schema_version` 视为 0 版。
fn migrate_to_current(mut value: serde_json::Value) -> Result<serde_json::Value> {
    let mut version = match value.get("schema_version") {
        None => 0,
        Some(raw) => u32::try_from(raw.as_u64().ok_or_else(|| {
            Error::InvalidAnnotation("schema_version must be an unsigned integer".to_string())
        })?)
        .map_err(|_| Error::InvalidAnnotation("schema_version is out of range".to_string()))?,
    };
    if version > SIDECAR_SCHEMA_VERSION {
        return Err(Error::UnsupportedSidecarVersion {
            found: version,
            supported: SIDECAR_SCHEMA_VERSION,
        });
    }
    while version < SIDECAR_SCHEMA_VERSION {
        value = migrate_step(value, version)?;
        version += 1;
    }
    Ok(value)
}

fn migrate_step(value: serde_json::Value, from: u32) -> Result<serde_json::Value> {
    match from {
        0 => migrate_0_to_1(value),
        _ => Err(Error::InvalidAnnotation(format!(
            "no sidecar migration defined from version {from}"
        ))),
    }
}

/// 0 → 1：0 版批注正文字段名为 `text`，且没有 kind / status / deleted / replies /
/// modified_at；逐项补齐并把 `text` 改名为 `body`，锚点结构不变。
fn migrate_0_to_1(mut value: serde_json::Value) -> Result<serde_json::Value> {
    let root = value
        .as_object_mut()
        .ok_or_else(|| Error::InvalidAnnotation("sidecar root must be an object".to_string()))?;
    root.insert(
        "schema_version".to_string(),
        serde_json::Value::from(SIDECAR_SCHEMA_VERSION),
    );
    if let Some(items) = root.get_mut("annotations").and_then(|v| v.as_array_mut()) {
        for item in items.iter_mut() {
            let Some(obj) = item.as_object_mut() else {
                continue;
            };
            if let Some(text) = obj.remove("text") {
                obj.entry("body".to_string()).or_insert(text);
            }
            obj.entry("kind".to_string())
                .or_insert_with(|| serde_json::Value::from("comment"));
            obj.entry("status".to_string())
                .or_insert_with(|| serde_json::Value::from("open"));
            obj.entry("deleted".to_string())
                .or_insert_with(|| serde_json::Value::from(false));
            obj.entry("replies".to_string())
                .or_insert_with(|| serde_json::Value::from(Vec::<serde_json::Value>::new()));
            if !obj.contains_key("modified_at") {
                let created = obj
                    .get("created_at")
                    .cloned()
                    .unwrap_or(serde_json::Value::Null);
                obj.insert("modified_at".to_string(), created);
            }
        }
    }
    Ok(value)
}

/// 重定位结果状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelocationStatus {
    /// 已定位，`Relocation::anchor` 为更新后的锚点。
    Located,
    /// 引用原文消失或位置多义，锚点孤立，不猜测位置。
    Orphaned,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Relocation {
    pub status: RelocationStatus,
    /// 定位成功时的新锚点；孤立时为 `None`。
    pub anchor: Option<DocxAnchor>,
}

/// 在（可能已被编辑的）文档上重定位 DOCX 锚点。
///
/// 顺序：先校验原定位处文本是否仍为引用原文；否则在全部段落中按引用原文
/// 精确搜索候选，唯一候选直接定位，多候选时用前后文消歧，仍多义或
/// 无候选时判 [`RelocationStatus::Orphaned`]。
pub fn relocate_docx_anchor(anchor: &DocxAnchor, document: &Document) -> Relocation {
    let orphaned = Relocation {
        status: RelocationStatus::Orphaned,
        anchor: None,
    };
    if !matches!(document.kind, Kind::DOCX) || anchor.quoted_text.is_empty() {
        return orphaned;
    }
    let index = SearchIndex::from_document(document);
    let mut candidates: Vec<DocxAnchor> = Vec::new();
    for entry in index.entries() {
        if entry.region.is_none() {
            continue;
        }
        let locator = StructuredLocator {
            page_index: entry.page_index,
            element_index: entry.element_index,
            region: entry.region.map(AnchorRegion::from),
            block_index: entry.block_index,
            paragraph_index: entry.paragraph_index,
            row: entry.row,
            column: entry.column,
        };
        for start_byte in find_occurrences(&entry.text, &anchor.quoted_text) {
            let end_byte = start_byte + anchor.quoted_text.len();
            candidates.push(build_anchor(
                locator.clone(),
                &entry.text,
                start_byte,
                end_byte,
            ));
        }
    }
    let located = |found: DocxAnchor| Relocation {
        status: RelocationStatus::Located,
        anchor: Some(found),
    };
    if candidates.is_empty() {
        return orphaned;
    }
    if candidates.len() == 1 {
        if let Some(found) = candidates.pop() {
            return located(found);
        }
    }
    // 多候选：先看原位置是否仍然成立（文本未动只是别处新增了相同片段）。
    if let Some(found) = candidates.iter().find(|candidate| {
        candidate.locator == anchor.locator
            && candidate.start_char == anchor.start_char
            && candidate.end_char == anchor.end_char
    }) {
        return located(found.clone());
    }
    // 再用捕获时的前后文消歧。
    let context_matches: Vec<&DocxAnchor> = candidates
        .iter()
        .filter(|candidate| candidate.prefix == anchor.prefix && candidate.suffix == anchor.suffix)
        .collect();
    if context_matches.len() == 1 {
        if let Some(found) = context_matches.into_iter().next() {
            return located(found.clone());
        }
    }
    orphaned
}

/// 按定位取出 DOCX 段落的渲染文本（与检索索引同一遍历口径）。
fn paragraph_text(document: &Document, locator: &StructuredLocator) -> Option<String> {
    let index = SearchIndex::from_document(document);
    let region: Option<TextRegion> = locator.region.map(TextRegion::from);
    index
        .entries()
        .iter()
        .find(|entry| {
            entry.page_index == locator.page_index
                && entry.element_index == locator.element_index
                && entry.region == region
                && entry.block_index == locator.block_index
                && entry.paragraph_index == locator.paragraph_index
                && entry.row == locator.row
                && entry.column == locator.column
        })
        .map(|entry| entry.text.clone())
}

/// 由段落文本与字节区间组装锚点（摘录引用、指纹与前后文）。
fn build_anchor(
    locator: StructuredLocator,
    paragraph_text: &str,
    start_byte: usize,
    end_byte: usize,
) -> DocxAnchor {
    let quoted_text = paragraph_text[start_byte..end_byte].to_string();
    let prefix: String = paragraph_text[..start_byte]
        .chars()
        .rev()
        .take(CONTEXT_CHARS)
        .collect::<Vec<char>>()
        .into_iter()
        .rev()
        .collect();
    let suffix: String = paragraph_text[end_byte..]
        .chars()
        .take(CONTEXT_CHARS)
        .collect();
    DocxAnchor {
        locator,
        start_char: utf16_len(&paragraph_text[..start_byte]),
        end_char: utf16_len(&paragraph_text[..end_byte]),
        quote_hash: quote_fingerprint(&quoted_text),
        quoted_text,
        prefix,
        suffix,
        ext: LocatorExtension::default(),
    }
}

/// FNV-1a 64 位指纹（十六进制）。仅作片段完整性核对，不作安全用途。
fn quote_fingerprint(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn utf16_len(text: &str) -> u32 {
    text.chars()
        .map(|ch| u32::try_from(ch.len_utf16()).unwrap_or(1))
        .sum()
}

/// 把 UTF-16 码元区间换算为字节区间；落在代理对中间或越界时返回 `None`。
fn utf16_range_to_byte_range(text: &str, start: u32, end: u32) -> Option<(usize, usize)> {
    let mut units = 0_u32;
    let mut start_byte = None;
    let mut end_byte = None;
    for (byte_idx, ch) in text.char_indices() {
        if units == start {
            start_byte = Some(byte_idx);
        }
        if units == end {
            end_byte = Some(byte_idx);
        }
        units += u32::try_from(ch.len_utf16()).unwrap_or(1);
    }
    if units == start {
        start_byte = Some(text.len());
    }
    if units == end {
        end_byte = Some(text.len());
    }
    match (start_byte, end_byte) {
        (Some(s), Some(e)) if s <= e => Some((s, e)),
        _ => None,
    }
}

fn find_occurrences(haystack: &str, needle: &str) -> Vec<usize> {
    if needle.is_empty() {
        return Vec::new();
    }
    haystack.match_indices(needle).map(|(idx, _)| idx).collect()
}
