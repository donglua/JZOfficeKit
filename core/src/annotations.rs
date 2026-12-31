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
//!
//! 0.23 批次 2 起，锚点补齐其余格式：XLSX 单元格锚点（[`XlsxAnchor`]）、
//! PPTX 形状内文本锚点（[`PptxAnchor`]）与 PDF 几何锚点（[`PdfAnchor`]，
//! 仅 sidecar 记录、core 不解析 PDF 也不重定位）；重定位语义三者与 DOCX
//! 一致。同时补齐批注管理 API（[`AnnotationSidecar::list`] /
//! [`AnnotationSidecar::insert`] / [`AnnotationSidecar::reply_to`] /
//! [`AnnotationSidecar::resolve`] / [`AnnotationSidecar::soft_delete`] 等），
//! 并提供正文编辑（[`AnnotationSidecar::update_body`]）与 sidecar 级批量
//! 重定位（[`relocate_sidecar_annotations`]），供查看器接入层使用。

use crate::model::{Document, Kind, SearchMatch, TextRegion};
use crate::search::SearchIndex;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// 当前 sidecar schema 版本。格式变更时递增，并为每个旧版本补一段迁移。
pub const SIDECAR_SCHEMA_VERSION: u32 = 1;

/// 引用原文前后各保留的上下文字符数，用于重定位时消歧同段重复文本。
const CONTEXT_CHARS: usize = 32;

/// 单次重定位允许扫描的最大候选数，超过即判孤立，避免高频短词放大耗时与内存。
/// 口径与 [`crate::search::MAX_SEARCH_MATCHES`] 一致。
pub const MAX_RELOCATION_CANDIDATES: usize = 1_000;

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
    /// 几何矩形数组（pdf 锚点预留，与 [`PdfAnchor::rects`] 同值）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rects: Option<Vec<[f32; 4]>>,
}

impl LocatorExtension {
    pub fn is_empty(&self) -> bool {
        self.part_uri.is_none()
            && self.sheet_name.is_none()
            && self.page_index.is_none()
            && self.rect.is_none()
            && self.rects.is_none()
    }
}

/// 文档锚点。按文档格式分变体：DOCX / XLSX / PPTX 为带引用原文的文本
/// 锚点，PDF 为仅 sidecar 记录的几何锚点。新增变体不改动既有变体的
/// 序列化形状，旧 sidecar 反序列化不受影响。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "format", rename_all = "snake_case")]
pub enum Anchor {
    Docx(DocxAnchor),
    Xlsx(XlsxAnchor),
    Pptx(PptxAnchor),
    Pdf(PdfAnchor),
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
        if !matches!(document.kind, Kind::DOCX) {
            return Err(Error::InvalidAnnotation(
                "docx anchor requires a DOCX document".to_string(),
            ));
        }
        if locator.region.is_none() || locator.block_index.is_none() {
            return Err(Error::InvalidAnnotation(
                "docx anchor locator requires region and block_index".to_string(),
            ));
        }
        let text = entry_text(document, locator).ok_or_else(|| {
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

    /// 从 JSON 文本读取 sidecar：旧 schema 自动迁移，未知高版本明确报错，
    /// 反序列化后对所有锚点执行完整性校验。
    pub fn from_json(text: &str) -> Result<Self> {
        let value: serde_json::Value = serde_json::from_str(text)?;
        let migrated = migrate_to_current(value)?;
        let sidecar: Self = serde_json::from_value(migrated)?;
        for annotation in &sidecar.annotations {
            if let Some(anchor) = &annotation.anchor {
                validate_anchor(anchor)?;
            }
        }
        Ok(sidecar)
    }

    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn load_path(path: &Path) -> Result<Self> {
        Self::from_json(&std::fs::read_to_string(path)?)
    }

    /// 写回 sidecar：同目录独占创建唯一临时文件，写入并 `sync_all` 后原子重命名，
    /// 保留已有目标文件权限并在失败时清理临时文件。
    pub fn save_path(&self, path: &Path) -> Result<()> {
        let content = self.to_json()?;
        let parent = match path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("sidecar.json");
        let existing_perms = std::fs::metadata(path).ok().map(|meta| meta.permissions());
        let (tmp_path, mut file) = create_unique_temp_file(parent, file_name)?;
        let write_result = (|| -> std::io::Result<()> {
            if let Some(perms) = existing_perms {
                file.set_permissions(perms)?;
            }
            file.write_all(content.as_bytes())?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&tmp_path, path)?;
            #[cfg(unix)]
            if let Ok(dir) = std::fs::File::open(parent) {
                let _ = dir.sync_all();
            }
            Ok(())
        })();
        if let Err(err) = write_result {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(err.into());
        }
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

static TMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn create_unique_temp_file(parent: &Path, file_name: &str) -> Result<(PathBuf, std::fs::File)> {
    let pid = std::process::id();
    for _ in 0..64 {
        let seq = TMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".{file_name}.{pid}.{seq}.tmp"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err.into()),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "failed to create unique temporary sidecar file",
    )
    .into())
}

/// 把任意旧版 sidecar JSON 迁移到当前 schema。缺 `schema_version` 视为 0 版。
fn migrate_to_current(value: serde_json::Value) -> Result<serde_json::Value> {
    migrate_to_version(value, SIDECAR_SCHEMA_VERSION, migrate_step)
}

fn migrate_to_version(
    mut value: serde_json::Value,
    target_version: u32,
    mut step: impl FnMut(serde_json::Value, u32) -> Result<serde_json::Value>,
) -> Result<serde_json::Value> {
    let mut version = match value.get("schema_version") {
        None => 0,
        Some(raw) => u32::try_from(raw.as_u64().ok_or_else(|| {
            Error::InvalidAnnotation("schema_version must be an unsigned integer".to_string())
        })?)
        .map_err(|_| Error::InvalidAnnotation("schema_version is out of range".to_string()))?,
    };
    if version > target_version {
        return Err(Error::UnsupportedSidecarVersion {
            found: version,
            supported: target_version,
        });
    }
    while version < target_version {
        value = step(value, version)?;
        version += 1;
        let root = value.as_object_mut().ok_or_else(|| {
            Error::InvalidAnnotation("sidecar root must be an object".to_string())
        })?;
        root.insert(
            "schema_version".to_string(),
            serde_json::Value::from(version),
        );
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
    root.insert("schema_version".to_string(), serde_json::Value::from(1));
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelocationStatus {
    /// 已定位，`Relocation::anchor` 为更新后的锚点。
    Located,
    /// 引用原文消失或位置多义，锚点孤立，不猜测位置。
    Orphaned,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnchorRelocation<T> {
    pub status: RelocationStatus,
    /// 定位成功时的新锚点；孤立时为 `None`。
    pub anchor: Option<T>,
}

/// DOCX 锚点重定位结果。
pub type Relocation = AnchorRelocation<DocxAnchor>;

/// sidecar 级批量重定位的逐条结果：与输入批注一一对应（同序、同 id）。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SidecarRelocation {
    /// 批注 id（与 [`Annotation::id`] 相同）。
    pub id: String,
    pub status: RelocationStatus,
    /// 定位成功时的新锚点；孤立时为 `None`。PDF 几何锚点与无锚点批注
    /// 不参与重定位，状态恒为 [`RelocationStatus::Located`]：前者原样
    /// 返回原锚点，后者为 `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor>,
}

/// 对 sidecar 内全部批注做批量重定位：DOCX / XLSX / PPTX 文本锚点按
/// 变体分发到逐锚点的 `relocate_*_anchor`；PDF 几何锚点没有文本层可
/// 校验，跳过重定位、恒不判孤立；无锚点批注同样恒为已定位。
/// 结果与 `sidecar.annotations` 同序、逐条对应，不修改 sidecar 本身，
/// 调用方按结果决定是否把新锚点写回。
pub fn relocate_sidecar_annotations(
    sidecar: &AnnotationSidecar,
    document: &Document,
) -> Vec<SidecarRelocation> {
    sidecar
        .annotations
        .iter()
        .map(|item| {
            let (status, anchor) = match &item.anchor {
                None => (RelocationStatus::Located, None),
                Some(Anchor::Pdf(pdf)) => {
                    (RelocationStatus::Located, Some(Anchor::Pdf(pdf.clone())))
                }
                Some(Anchor::Docx(inner)) => {
                    let result = relocate_docx_anchor(inner, document);
                    (result.status, result.anchor.map(Anchor::Docx))
                }
                Some(Anchor::Xlsx(inner)) => {
                    let result = relocate_xlsx_anchor(inner, document);
                    (result.status, result.anchor.map(Anchor::Xlsx))
                }
                Some(Anchor::Pptx(inner)) => {
                    let result = relocate_pptx_anchor(inner, document);
                    (result.status, result.anchor.map(Anchor::Pptx))
                }
            };
            SidecarRelocation {
                id: item.id.clone(),
                status,
                anchor,
            }
        })
        .collect()
}

/// 在（可能已被编辑的）文档上重定位 DOCX 锚点。
///
/// 顺序：在全部段落中按引用原文精确搜索候选；唯一候选直接定位，
/// 多候选优先用前后文消歧（唯一上下文直接采用；多处上下文相同时再用原位置
/// 消歧；无上下文匹配时回退到原位置），仍多义或无候选时判
/// [`RelocationStatus::Orphaned`]。
pub fn relocate_docx_anchor(anchor: &DocxAnchor, document: &Document) -> Relocation {
    let orphaned = Relocation {
        status: RelocationStatus::Orphaned,
        anchor: None,
    };
    if !matches!(document.kind, Kind::DOCX)
        || validate_text_anchor(
            "docx",
            anchor.start_char,
            anchor.end_char,
            &anchor.quoted_text,
            &anchor.quote_hash,
        )
        .is_err()
    {
        return orphaned;
    }
    let index = SearchIndex::from_document(document);
    let mut candidates: Vec<CandidateRef<'_>> = Vec::new();
    for entry in index.entries() {
        if entry.region.is_none() {
            continue;
        }
        let remaining = MAX_RELOCATION_CANDIDATES.saturating_sub(candidates.len());
        let Some(hits) = scan_occurrences(&entry.text, &anchor.quoted_text, remaining) else {
            return orphaned;
        };
        if hits.is_empty() {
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
        for hit in hits {
            candidates.push(CandidateRef {
                locator: locator.clone(),
                text: &entry.text,
                start_byte: hit.start_byte,
                end_byte: hit.end_byte,
                start_char: hit.start_char,
                end_char: hit.end_char,
            });
        }
    }
    // 消歧顺序与其它格式锚点共用同一实现（见 `disambiguate`）：
    // 唯一候选直接定位，多候选优先按前后文消歧、再用原位置，仍多义判孤立。
    match disambiguate(
        candidates,
        |candidate| {
            candidate.locator == anchor.locator
                && candidate.start_char == anchor.start_char
                && candidate.end_char == anchor.end_char
        },
        |candidate| context_slices(candidate.text, candidate.start_byte, candidate.end_byte),
        &anchor.prefix,
        &anchor.suffix,
    ) {
        Some(found) => Relocation {
            status: RelocationStatus::Located,
            anchor: Some(build_anchor_with_offsets(
                found.locator.clone(),
                found.text,
                found.start_byte,
                found.end_byte,
                found.start_char,
                found.end_char,
                preserve_ext_for_docx(&anchor.ext, anchor.locator.region, found.locator.region),
            )),
        },
        None => orphaned,
    }
}

/// 按定位取出检索条目的渲染文本（DOCX 段落 / XLSX 单元格 / PPTX 形状内
/// 段落，与检索索引同一遍历口径，三种文本锚点共用）。
fn entry_text(document: &Document, locator: &StructuredLocator) -> Option<String> {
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
    let core = core_from_bytes(paragraph_text, start_byte, end_byte);
    DocxAnchor {
        locator,
        start_char: core.start_char,
        end_char: core.end_char,
        quote_hash: core.quote_hash,
        quoted_text: core.quoted_text,
        prefix: core.prefix,
        suffix: core.suffix,
        ext: LocatorExtension::default(),
    }
}

fn build_anchor_with_offsets(
    locator: StructuredLocator,
    paragraph_text: &str,
    start_byte: usize,
    end_byte: usize,
    start_char: u32,
    end_char: u32,
    ext: LocatorExtension,
) -> DocxAnchor {
    let core = core_from_offsets(paragraph_text, start_byte, end_byte, start_char, end_char);
    DocxAnchor {
        locator,
        start_char: core.start_char,
        end_char: core.end_char,
        quote_hash: core.quote_hash,
        quoted_text: core.quoted_text,
        prefix: core.prefix,
        suffix: core.suffix,
        ext,
    }
}

/// 校验文本锚点不变量：引用非空、区间正向、指纹与引用原文一致。
fn validate_text_anchor(
    format: &str,
    start_char: u32,
    end_char: u32,
    quoted_text: &str,
    quote_hash: &str,
) -> Result<()> {
    if quoted_text.is_empty() {
        return Err(Error::InvalidAnnotation(format!(
            "{format} anchor quoted_text must not be empty"
        )));
    }
    if end_char <= start_char {
        return Err(Error::InvalidAnnotation(format!(
            "{format} anchor range is empty or reversed: {start_char}..{end_char}"
        )));
    }
    let expected = quote_fingerprint(quoted_text);
    if quote_hash != expected {
        return Err(Error::InvalidAnnotation(format!(
            "{format} anchor quote_hash mismatch: expected {expected}, got {quote_hash}"
        )));
    }
    Ok(())
}

fn validate_anchor(anchor: &Anchor) -> Result<()> {
    match anchor {
        Anchor::Docx(docx) => validate_text_anchor(
            "docx",
            docx.start_char,
            docx.end_char,
            &docx.quoted_text,
            &docx.quote_hash,
        ),
        Anchor::Xlsx(xlsx) => validate_text_anchor(
            "xlsx",
            xlsx.start_char,
            xlsx.end_char,
            &xlsx.quoted_text,
            &xlsx.quote_hash,
        ),
        Anchor::Pptx(pptx) => validate_text_anchor(
            "pptx",
            pptx.start_char,
            pptx.end_char,
            &pptx.quoted_text,
            &pptx.quote_hash,
        ),
        Anchor::Pdf(pdf) => pdf.validate(),
    }
}

fn preserve_ext_for_docx(
    ext: &LocatorExtension,
    old_region: Option<AnchorRegion>,
    new_region: Option<AnchorRegion>,
) -> LocatorExtension {
    let mut preserved = ext.clone();
    if old_region != new_region {
        preserved.part_uri = None;
    }
    preserved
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

#[derive(Clone)]
struct CandidateRef<'a> {
    locator: StructuredLocator,
    text: &'a str,
    start_byte: usize,
    end_byte: usize,
    start_char: u32,
    end_char: u32,
}

struct OccurrenceHit {
    start_byte: usize,
    end_byte: usize,
    start_char: u32,
    end_char: u32,
}

/// 单遍扫描 `needle` 在 `haystack` 中所有字符边界起点（包含重叠匹配），
/// 同步维护 UTF-16 码元偏移避免 O(n²) 重复计算；候选数超过 `limit` 时返回 `None`。
fn scan_occurrences(haystack: &str, needle: &str, limit: usize) -> Option<Vec<OccurrenceHit>> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return Some(Vec::new());
    }
    let needle_utf16 = utf16_len(needle);
    let max_start = haystack.len() - needle.len();
    let mut hits = Vec::new();
    let mut utf16_pos = 0_u32;
    for (byte_idx, ch) in haystack.char_indices() {
        if byte_idx > max_start {
            break;
        }
        if haystack[byte_idx..].starts_with(needle) {
            if hits.len() >= limit {
                return None;
            }
            hits.push(OccurrenceHit {
                start_byte: byte_idx,
                end_byte: byte_idx + needle.len(),
                start_char: utf16_pos,
                end_char: utf16_pos + needle_utf16,
            });
        }
        utf16_pos += u32::try_from(ch.len_utf16()).unwrap_or(1);
    }
    Some(hits)
}

/// 提取字节区间前后各至多 [`CONTEXT_CHARS`] 个字符的零拷贝切片。
fn context_slices(text: &str, start_byte: usize, end_byte: usize) -> (&str, &str) {
    let prefix_start = text[..start_byte]
        .char_indices()
        .rev()
        .nth(CONTEXT_CHARS.saturating_sub(1))
        .map_or(0, |(idx, _)| idx);
    let suffix_end = text[end_byte..]
        .char_indices()
        .nth(CONTEXT_CHARS)
        .map_or(text.len(), |(idx, _)| end_byte + idx);
    (&text[prefix_start..start_byte], &text[end_byte..suffix_end])
}

// ---------------------------------------------------------------------------
// 0.23 批次 2：xlsx / pptx / pdf 锚点与批注管理 API
// ---------------------------------------------------------------------------

/// 引用原文在宿主文本中的锚点内核：三种文本锚点（docx / xlsx / pptx）
/// 共用同一套引用、指纹与前后文口径，保证重定位语义逐字一致。
struct TextAnchorCore {
    start_char: u32,
    end_char: u32,
    quoted_text: String,
    quote_hash: String,
    prefix: String,
    suffix: String,
}

/// 按 UTF-16 码元区间从宿主文本摘录锚点内核；区间为空、反转或越界时报错。
fn text_anchor_core(text: &str, start_char: u32, end_char: u32) -> Result<TextAnchorCore> {
    if end_char <= start_char {
        return Err(Error::InvalidAnnotation(format!(
            "anchor range is empty or reversed: {start_char}..{end_char}"
        )));
    }
    let (start_byte, end_byte) =
        utf16_range_to_byte_range(text, start_char, end_char).ok_or_else(|| {
            Error::InvalidAnnotation(format!(
                "anchor range {start_char}..{end_char} is out of text bounds"
            ))
        })?;
    Ok(core_from_bytes(text, start_byte, end_byte))
}

/// 按字节区间组装锚点内核（摘录引用、指纹与前后文）。
fn core_from_bytes(text: &str, start_byte: usize, end_byte: usize) -> TextAnchorCore {
    let start_char = utf16_len(&text[..start_byte]);
    let end_char = start_char + utf16_len(&text[start_byte..end_byte]);
    core_from_offsets(text, start_byte, end_byte, start_char, end_char)
}

/// 按已算好的 UTF-16 偏移组装锚点内核（重定位时只对最终胜出候选物化）。
fn core_from_offsets(
    text: &str,
    start_byte: usize,
    end_byte: usize,
    start_char: u32,
    end_char: u32,
) -> TextAnchorCore {
    let quoted_text = text[start_byte..end_byte].to_string();
    let (prefix, suffix) = context_slices(text, start_byte, end_byte);
    TextAnchorCore {
        start_char,
        end_char,
        quote_hash: quote_fingerprint(&quoted_text),
        quoted_text,
        prefix: prefix.to_string(),
        suffix: suffix.to_string(),
    }
}

/// 多候选消歧（三种文本锚点共用，顺序见 ADR-0004）：
/// 唯一候选直接定位；多候选优先匹配前后文：
/// - 上下文唯一匹配时直接采用（避免插入段落/行后原坐标恰好落到另一处重复文本）；
/// - 多个候选上下文均匹配时，再用原位置消歧；
/// - 上下文无匹配时，回退到原位置（仅唯一命中时采纳）；
///
/// 仍多义或无候选时返回 `None`（判孤立，不猜测位置）。
fn disambiguate<T: Clone>(
    candidates: Vec<T>,
    is_original: impl Fn(&T) -> bool,
    context: impl Fn(&T) -> (&str, &str),
    prefix: &str,
    suffix: &str,
) -> Option<T> {
    if candidates.is_empty() {
        return None;
    }
    if candidates.len() == 1 {
        return candidates.into_iter().next();
    }
    let context_matches: Vec<&T> = candidates
        .iter()
        .filter(|candidate| {
            let (candidate_prefix, candidate_suffix) = context(candidate);
            candidate_prefix == prefix && candidate_suffix == suffix
        })
        .collect();
    if context_matches.len() == 1 {
        return Some(context_matches[0].clone());
    }
    let pool: Vec<&T> = if context_matches.len() > 1 {
        context_matches
    } else {
        candidates.iter().collect()
    };
    let mut original_matches = pool.into_iter().filter(|candidate| is_original(candidate));
    let first = original_matches.next()?;
    if original_matches.next().is_some() {
        return None;
    }
    Some(first.clone())
}

/// 0-based 行列号换算为 A1 形式单元格引用（如 row 1 / column 1 → `B2`），
/// 仅作展示与人工核对，不参与定位计算。
fn cell_reference(row: u32, column: u32) -> String {
    let mut letters = String::new();
    let mut rest = column + 1;
    while rest > 0 {
        rest -= 1;
        let ch = char::from(b'A' + u8::try_from(rest % 26).unwrap_or(0));
        letters.insert(0, ch);
        rest /= 26;
    }
    format!("{letters}{}", row + 1)
}

/// XLSX 批注锚点：工作表 + 单元格定位 + 引用原文双保险。
///
/// 定位复用全文检索的单元格条目口径（工作表序号 + 行列），不另建坐标系；
/// 工作表名同时写入锚点本体与 [`LocatorExtension::sheet_name`]，
/// 重定位按工作表名找表，改名或删表后找不到表即判孤立。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct XlsxAnchor {
    /// 单元格定位（与 SearchMatch 同口径：page_index 为工作表序号，
    /// row / column 为单元格行列）。
    pub locator: StructuredLocator,
    /// 工作表名，捕获时从文档模型读取。
    pub sheet_name: String,
    /// 单元格行号（0-based）。
    pub row: u32,
    /// 单元格列号（0-based）。
    pub column: u32,
    /// A1 形式单元格引用（如 `B2`），由 row / column 换算，仅作展示。
    pub cell_ref: String,
    /// 引用区间在单元格文本中的起始 UTF-16 码元偏移（包含）。
    pub start_char: u32,
    /// 引用区间结束 UTF-16 码元偏移（不包含）。
    pub end_char: u32,
    /// 引用原文片段，重定位时按此文本在原工作表内精确搜索。
    pub quoted_text: String,
    /// 引用原文的 FNV-1a 64 位指纹（十六进制）。
    pub quote_hash: String,
    /// 引用前文上下文（单元格文本内，至多 [`CONTEXT_CHARS`] 个字符）。
    #[serde(default)]
    pub prefix: String,
    /// 引用后文上下文，语义同上。
    #[serde(default)]
    pub suffix: String,
    /// 结构化定位预留扩展；本变体填充 `sheet_name`。
    #[serde(default, skip_serializing_if = "LocatorExtension::is_empty")]
    pub ext: LocatorExtension,
}

impl XlsxAnchor {
    /// 在已解析的 XLSX 文档上捕获锚点：按定位取出单元格文本，校验字符
    /// 区间后摘录引用原文、指纹与前后文。定位不到单元格或区间越界时报错。
    pub fn capture(
        document: &Document,
        locator: &StructuredLocator,
        start_char: u32,
        end_char: u32,
    ) -> Result<Self> {
        if !matches!(document.kind, Kind::XLSX) {
            return Err(Error::InvalidAnnotation(
                "xlsx anchor requires an XLSX document".to_string(),
            ));
        }
        let (row, column) = match (locator.row, locator.column) {
            (Some(row), Some(column)) => (row, column),
            _ => {
                return Err(Error::InvalidAnnotation(
                    "xlsx anchor locator requires row and column".to_string(),
                ))
            }
        };
        let sheet_index = usize::try_from(locator.page_index).unwrap_or(usize::MAX);
        let sheet_name = document
            .sheets
            .get(sheet_index)
            .map(|sheet| sheet.name.clone())
            .ok_or_else(|| {
                Error::InvalidAnnotation(format!(
                    "sheet index out of range: {}",
                    locator.page_index
                ))
            })?;
        let text = entry_text(document, locator).ok_or_else(|| {
            Error::InvalidAnnotation(format!("anchor cell not found: {locator:?}"))
        })?;
        let core = text_anchor_core(&text, start_char, end_char)?;
        Ok(Self {
            locator: locator.clone(),
            sheet_name: sheet_name.clone(),
            row,
            column,
            cell_ref: cell_reference(row, column),
            start_char: core.start_char,
            end_char: core.end_char,
            quoted_text: core.quoted_text,
            quote_hash: core.quote_hash,
            prefix: core.prefix,
            suffix: core.suffix,
            ext: LocatorExtension {
                sheet_name: Some(sheet_name),
                ..LocatorExtension::default()
            },
        })
    }
}

/// 在（可能已被编辑的）XLSX 文档上重定位锚点，语义与 DOCX 一致：
/// 先校验原单元格原位置，再在原工作表内按引用原文精确搜索候选，
/// 多候选用前后文消歧；工作表改名/删除、原文消失或仍多义时判孤立。
pub fn relocate_xlsx_anchor(
    anchor: &XlsxAnchor,
    document: &Document,
) -> AnchorRelocation<XlsxAnchor> {
    let orphaned = AnchorRelocation {
        status: RelocationStatus::Orphaned,
        anchor: None,
    };
    if !matches!(document.kind, Kind::XLSX)
        || validate_text_anchor(
            "xlsx",
            anchor.start_char,
            anchor.end_char,
            &anchor.quoted_text,
            &anchor.quote_hash,
        )
        .is_err()
    {
        return orphaned;
    }
    let Some(sheet_index) = document
        .sheets
        .iter()
        .position(|sheet| sheet.name == anchor.sheet_name)
    else {
        return orphaned;
    };
    let sheet_index = u32::try_from(sheet_index).unwrap_or(u32::MAX);
    let index = SearchIndex::from_document(document);
    let mut candidates: Vec<CandidateRef<'_>> = Vec::new();
    for entry in index.entries() {
        if entry.page_index != sheet_index {
            continue;
        }
        let (Some(_), Some(_)) = (entry.row, entry.column) else {
            continue;
        };
        let remaining = MAX_RELOCATION_CANDIDATES.saturating_sub(candidates.len());
        let Some(hits) = scan_occurrences(&entry.text, &anchor.quoted_text, remaining) else {
            return orphaned;
        };
        if hits.is_empty() {
            continue;
        }
        let locator = StructuredLocator {
            page_index: entry.page_index,
            element_index: entry.element_index,
            region: None,
            block_index: None,
            paragraph_index: entry.paragraph_index,
            row: entry.row,
            column: entry.column,
        };
        for hit in hits {
            candidates.push(CandidateRef {
                locator: locator.clone(),
                text: &entry.text,
                start_byte: hit.start_byte,
                end_byte: hit.end_byte,
                start_char: hit.start_char,
                end_char: hit.end_char,
            });
        }
    }
    match disambiguate(
        candidates,
        |candidate| {
            candidate.locator == anchor.locator
                && candidate.start_char == anchor.start_char
                && candidate.end_char == anchor.end_char
        },
        |candidate| context_slices(candidate.text, candidate.start_byte, candidate.end_byte),
        &anchor.prefix,
        &anchor.suffix,
    ) {
        Some(found) => {
            let row = found.locator.row.unwrap_or(anchor.row);
            let column = found.locator.column.unwrap_or(anchor.column);
            let core = core_from_offsets(
                found.text,
                found.start_byte,
                found.end_byte,
                found.start_char,
                found.end_char,
            );
            AnchorRelocation {
                status: RelocationStatus::Located,
                anchor: Some(XlsxAnchor {
                    locator: found.locator,
                    sheet_name: anchor.sheet_name.clone(),
                    row,
                    column,
                    cell_ref: cell_reference(row, column),
                    start_char: core.start_char,
                    end_char: core.end_char,
                    quoted_text: core.quoted_text,
                    quote_hash: core.quote_hash,
                    prefix: core.prefix,
                    suffix: core.suffix,
                    ext: LocatorExtension {
                        sheet_name: Some(anchor.sheet_name.clone()),
                        ..anchor.ext.clone()
                    },
                }),
            }
        }
        None => orphaned,
    }
}

/// PPTX 批注锚点：幻灯片 + 形状内段落定位 + 引用原文双保险。
///
/// 定位复用全文检索条目口径（page_index 为幻灯片序号，element_index 为
/// 形状序号，paragraph_index 为形状内段落序号），不另建坐标系；
/// 幻灯片序号同时写入 [`LocatorExtension::page_index`]。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PptxAnchor {
    /// 形状内段落定位（与 SearchMatch 同口径）。
    pub locator: StructuredLocator,
    /// 幻灯片序号（0-based），与 `locator.page_index` 同值，冗余保存便于
    /// 查看器层直接按页筛选。
    pub slide_index: u32,
    /// 形状在幻灯片内的序号（0-based），与 `locator.element_index` 同值。
    pub element_index: u32,
    /// 段落在形状内的序号（0-based），与 `locator.paragraph_index` 同值。
    pub paragraph_index: u32,
    /// 引用区间在段落文本中的起始 UTF-16 码元偏移（包含）。
    pub start_char: u32,
    /// 引用区间结束 UTF-16 码元偏移（不包含）。
    pub end_char: u32,
    /// 引用原文片段，重定位时按此文本全局精确搜索。
    pub quoted_text: String,
    /// 引用原文的 FNV-1a 64 位指纹（十六进制）。
    pub quote_hash: String,
    /// 引用前文上下文（至多 [`CONTEXT_CHARS`] 个字符）。
    #[serde(default)]
    pub prefix: String,
    /// 引用后文上下文，语义同上。
    #[serde(default)]
    pub suffix: String,
    /// 结构化定位预留扩展；本变体填充 `page_index`。
    #[serde(default, skip_serializing_if = "LocatorExtension::is_empty")]
    pub ext: LocatorExtension,
}

impl PptxAnchor {
    /// 在已解析的 PPTX 文档上捕获锚点：按定位取出形状内段落文本，校验
    /// 字符区间后摘录引用原文、指纹与前后文。定位不到段落或区间越界时报错。
    pub fn capture(
        document: &Document,
        locator: &StructuredLocator,
        start_char: u32,
        end_char: u32,
    ) -> Result<Self> {
        if !matches!(document.kind, Kind::PPTX) {
            return Err(Error::InvalidAnnotation(
                "pptx anchor requires a PPTX document".to_string(),
            ));
        }
        let text = entry_text(document, locator).ok_or_else(|| {
            Error::InvalidAnnotation(format!("anchor paragraph not found: {locator:?}"))
        })?;
        let core = text_anchor_core(&text, start_char, end_char)?;
        Ok(Self {
            locator: locator.clone(),
            slide_index: locator.page_index,
            element_index: locator.element_index,
            paragraph_index: locator.paragraph_index,
            start_char: core.start_char,
            end_char: core.end_char,
            quoted_text: core.quoted_text,
            quote_hash: core.quote_hash,
            prefix: core.prefix,
            suffix: core.suffix,
            ext: LocatorExtension {
                page_index: Some(locator.page_index),
                ..LocatorExtension::default()
            },
        })
    }
}

/// 在（可能已被编辑的）PPTX 文档上重定位锚点，语义与 DOCX 一致：
/// 先校验原位置，再按引用原文全局精确搜索候选，多候选用前后文消歧；
/// 原文消失或仍多义时判孤立。
pub fn relocate_pptx_anchor(
    anchor: &PptxAnchor,
    document: &Document,
) -> AnchorRelocation<PptxAnchor> {
    let orphaned = AnchorRelocation {
        status: RelocationStatus::Orphaned,
        anchor: None,
    };
    if !matches!(document.kind, Kind::PPTX)
        || validate_text_anchor(
            "pptx",
            anchor.start_char,
            anchor.end_char,
            &anchor.quoted_text,
            &anchor.quote_hash,
        )
        .is_err()
    {
        return orphaned;
    }
    let index = SearchIndex::from_document(document);
    let mut candidates: Vec<CandidateRef<'_>> = Vec::new();
    for entry in index.entries() {
        let remaining = MAX_RELOCATION_CANDIDATES.saturating_sub(candidates.len());
        let Some(hits) = scan_occurrences(&entry.text, &anchor.quoted_text, remaining) else {
            return orphaned;
        };
        if hits.is_empty() {
            continue;
        }
        let locator = StructuredLocator {
            page_index: entry.page_index,
            element_index: entry.element_index,
            region: None,
            block_index: None,
            paragraph_index: entry.paragraph_index,
            row: entry.row,
            column: entry.column,
        };
        for hit in hits {
            candidates.push(CandidateRef {
                locator: locator.clone(),
                text: &entry.text,
                start_byte: hit.start_byte,
                end_byte: hit.end_byte,
                start_char: hit.start_char,
                end_char: hit.end_char,
            });
        }
    }
    match disambiguate(
        candidates,
        |candidate| {
            candidate.locator == anchor.locator
                && candidate.start_char == anchor.start_char
                && candidate.end_char == anchor.end_char
        },
        |candidate| context_slices(candidate.text, candidate.start_byte, candidate.end_byte),
        &anchor.prefix,
        &anchor.suffix,
    ) {
        Some(found) => {
            let core = core_from_offsets(
                found.text,
                found.start_byte,
                found.end_byte,
                found.start_char,
                found.end_char,
            );
            let mut ext = anchor.ext.clone();
            if found.locator.page_index != anchor.slide_index {
                ext.part_uri = None;
            }
            ext.page_index = Some(found.locator.page_index);
            AnchorRelocation {
                status: RelocationStatus::Located,
                anchor: Some(PptxAnchor {
                    slide_index: found.locator.page_index,
                    element_index: found.locator.element_index,
                    paragraph_index: found.locator.paragraph_index,
                    ext,
                    locator: found.locator,
                    start_char: core.start_char,
                    end_char: core.end_char,
                    quoted_text: core.quoted_text,
                    quote_hash: core.quote_hash,
                    prefix: core.prefix,
                    suffix: core.suffix,
                }),
            }
        }
        None => orphaned,
    }
}

/// PDF 锚点的坐标空间自述固定值：PDF 规范的用户空间（未旋转口径）。
pub const PDF_COORD_SPACE: &str = "pdf_user_space_unrotated";
/// PDF 锚点的坐标原点自述固定值：左下原点。
pub const PDF_COORD_ORIGIN: &str = "lower_left";
/// PDF 锚点的单位自述固定值：pt。
pub const PDF_COORD_UNIT: &str = "pt";

/// PDF 批注原文片段的最大保留字符数，超出部分在构建时截断。
pub const MAX_PDF_QUOTE_CHARS: usize = 128;

fn default_pdf_coord_space() -> String {
    PDF_COORD_SPACE.to_string()
}

fn default_pdf_coord_origin() -> String {
    PDF_COORD_ORIGIN.to_string()
}

fn default_pdf_coord_unit() -> String {
    PDF_COORD_UNIT.to_string()
}

/// PDF 几何锚点（仅 sidecar 侧）：core 不解析 PDF，本变体只记录页序号与
/// 几何矩形，供查看器层以同一 sidecar 格式保存 PDF 批注。core 只负责
/// 序列化 / 反序列化与字段校验，不做重定位——没有文本层就无从按引用
/// 原文搜索，查看器层不得假设 core 能重定位它。
///
/// 坐标口径（2026-12-30 定版，首批 PDF 批注数据落盘前定死）：存 PDF
/// 规范的用户空间坐标——未旋转、左下原点、单位 pt，不存任何渲染框架
/// 的页面坐标原值，框架侧负责在读写时换算。多行选区逐行一个矩形存入
/// [`PdfAnchor::rects`]，不存并集矩形。基准框口径（MediaBox 绝对坐标 /
/// CropBox 相对）尚未定死：[`PdfAnchor::base_box`] 只预留位置、当前不
/// 校验，待门测试实测后另行定死并收紧校验。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfAnchor {
    /// PDF 页序号（0-based）。
    pub page_index: u32,
    /// 几何矩形数组，每项为 `[x, y, width, height]`（PDF 用户空间，
    /// 未旋转、左下原点、单位 pt）；多行选区逐行一项，至少一项。
    pub rects: Vec<[f32; 4]>,
    /// 选区原文片段（构建时截断至 [`MAX_PDF_QUOTE_CHARS`] 个字符），
    /// 只作校验指纹，不作定位真源——定位只认页序号与矩形。
    #[serde(default)]
    pub quote: String,
    /// 坐标空间自述：固定为 [`PDF_COORD_SPACE`]，校验时不接受其它值。
    #[serde(default = "default_pdf_coord_space")]
    pub coord_space: String,
    /// 坐标原点自述：固定为 [`PDF_COORD_ORIGIN`]。
    #[serde(default = "default_pdf_coord_origin")]
    pub origin: String,
    /// 单位自述：固定为 [`PDF_COORD_UNIT`]。
    #[serde(default = "default_pdf_coord_unit")]
    pub unit: String,
    /// 基准框口径自述（MediaBox / CropBox）：口径未定死前只预留，
    /// 当前不校验、查看器层可不填。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_box: Option<String>,
    /// 结构化定位预留扩展；本变体填充 `page_index` 与 `rects`，与本体同值。
    #[serde(default, skip_serializing_if = "LocatorExtension::is_empty")]
    pub ext: LocatorExtension,
}

impl PdfAnchor {
    /// 构建并校验几何锚点：`quote` 截断至 [`MAX_PDF_QUOTE_CHARS`] 个
    /// 字符，坐标自述字段填固定值，矩形数组至少一项且每项合法。
    pub fn new(page_index: u32, rects: Vec<[f32; 4]>, quote: &str) -> Result<Self> {
        let anchor = Self {
            page_index,
            rects: rects.clone(),
            quote: quote.chars().take(MAX_PDF_QUOTE_CHARS).collect(),
            coord_space: default_pdf_coord_space(),
            origin: default_pdf_coord_origin(),
            unit: default_pdf_coord_unit(),
            base_box: None,
            ext: LocatorExtension {
                page_index: Some(page_index),
                rects: Some(rects),
                ..LocatorExtension::default()
            },
        };
        anchor.validate()?;
        Ok(anchor)
    }

    /// 校验锚点字段：矩形数组非空、每项数值有限且宽高为正，原文片段
    /// 不超过截断上限，坐标自述为固定口径，且预留扩展（若存在）与本体
    /// 页序号 / 矩形数组一致，不允许两处口径漂移。`base_box` 口径未
    /// 定死，当前不校验。
    pub fn validate(&self) -> Result<()> {
        if self.rects.is_empty() {
            return Err(Error::InvalidAnnotation(
                "pdf anchor rects must not be empty".to_string(),
            ));
        }
        for rect in &self.rects {
            let [x, y, width, height] = *rect;
            if ![x, y, width, height].iter().all(|value| value.is_finite()) {
                return Err(Error::InvalidAnnotation(format!(
                    "pdf anchor rect must be finite: {rect:?}"
                )));
            }
            if width <= 0.0 || height <= 0.0 {
                return Err(Error::InvalidAnnotation(format!(
                    "pdf anchor rect width/height must be positive: {rect:?}"
                )));
            }
        }
        if self.quote.chars().count() > MAX_PDF_QUOTE_CHARS {
            return Err(Error::InvalidAnnotation(format!(
                "pdf anchor quote exceeds {MAX_PDF_QUOTE_CHARS} chars and must be truncated"
            )));
        }
        if self.coord_space != PDF_COORD_SPACE {
            return Err(Error::InvalidAnnotation(format!(
                "pdf anchor coord_space must be {PDF_COORD_SPACE}: {}",
                self.coord_space
            )));
        }
        if self.origin != PDF_COORD_ORIGIN {
            return Err(Error::InvalidAnnotation(format!(
                "pdf anchor origin must be {PDF_COORD_ORIGIN}: {}",
                self.origin
            )));
        }
        if self.unit != PDF_COORD_UNIT {
            return Err(Error::InvalidAnnotation(format!(
                "pdf anchor unit must be {PDF_COORD_UNIT}: {}",
                self.unit
            )));
        }
        if let Some(page_index) = self.ext.page_index {
            if page_index != self.page_index {
                return Err(Error::InvalidAnnotation(
                    "pdf anchor ext.page_index disagrees with page_index".to_string(),
                ));
            }
        }
        if let Some(rects) = &self.ext.rects {
            if *rects != self.rects {
                return Err(Error::InvalidAnnotation(
                    "pdf anchor ext.rects disagrees with rects".to_string(),
                ));
            }
        }
        if let Some(rect) = self.ext.rect {
            if self.rects.first() != Some(&rect) {
                return Err(Error::InvalidAnnotation(
                    "pdf anchor ext.rect disagrees with rects[0]".to_string(),
                ));
            }
        }
        Ok(())
    }
}

/// 批注列表筛选口径，供查看器层列表页直接使用。
///
/// 默认（[`AnnotationFilter::default`]）：不限状态与类型，**不含**软删批注。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnnotationFilter {
    /// 限定状态；`None` 表示不限。
    pub status: Option<AnnotationStatus>,
    /// 限定类型；`None` 表示不限。
    pub kind: Option<AnnotationKind>,
    /// 为 `true` 时软删批注也进入结果；默认 `false`。
    pub include_deleted: bool,
}

impl AnnotationSidecar {
    /// 按筛选口径列出批注（保持 sidecar 内的存储顺序）。
    pub fn list(&self, filter: &AnnotationFilter) -> Vec<&Annotation> {
        self.annotations
            .iter()
            .filter(|item| filter.include_deleted || !item.deleted)
            .filter(|item| filter.status.is_none_or(|status| item.status == status))
            .filter(|item| filter.kind.is_none_or(|kind| item.kind == kind))
            .collect()
    }

    /// 新增批注：id 必须唯一，且 PDF 几何锚点须先通过校验。
    /// 与 [`AnnotationSidecar::add`] 的区别是本入口做完整性校验，
    /// 查看器接入层应优先用它。
    pub fn insert(&mut self, annotation: Annotation) -> Result<()> {
        if self.annotations.iter().any(|item| item.id == annotation.id) {
            return Err(Error::InvalidAnnotation(format!(
                "duplicate annotation id: {}",
                annotation.id
            )));
        }
        if let Some(anchor) = &annotation.anchor {
            validate_anchor(anchor)?;
        }
        self.annotations.push(annotation);
        Ok(())
    }

    /// 给指定批注追加一条回复，并把批注的 `modified_at` 同步为回复的
    /// `modified_at`。批注不存在或已软删时报错。
    pub fn reply_to(&mut self, id: &str, reply: Reply) -> Result<()> {
        let item = self
            .get_mut(id)
            .ok_or_else(|| Error::InvalidAnnotation(format!("annotation not found: {id}")))?;
        if item.deleted {
            return Err(Error::InvalidAnnotation(format!(
                "annotation is deleted: {id}"
            )));
        }
        item.modified_at = reply.modified_at.clone();
        item.replies.push(reply);
        Ok(())
    }

    /// 修改批注正文并同步 `modified_at`（由调用方提供）。
    /// 批注不存在或已软删时报错，口径与 [`AnnotationSidecar::reply_to`]
    /// 一致；接入层改正在此入口，不要绕过校验直接改字段。
    pub fn update_body(&mut self, id: &str, body: &str, modified_at: &str) -> Result<()> {
        let item = self
            .get_mut(id)
            .ok_or_else(|| Error::InvalidAnnotation(format!("annotation not found: {id}")))?;
        if item.deleted {
            return Err(Error::InvalidAnnotation(format!(
                "annotation is deleted: {id}"
            )));
        }
        item.body = body.to_string();
        item.modified_at = modified_at.to_string();
        Ok(())
    }

    /// 把批注置为已解决，`modified_at` 由调用方提供。
    pub fn resolve(&mut self, id: &str, modified_at: &str) -> Result<()> {
        self.set_status(id, AnnotationStatus::Resolved, modified_at)
    }

    /// 把批注重新置为打开，`modified_at` 由调用方提供。
    pub fn reopen(&mut self, id: &str, modified_at: &str) -> Result<()> {
        self.set_status(id, AnnotationStatus::Open, modified_at)
    }

    fn set_status(&mut self, id: &str, status: AnnotationStatus, modified_at: &str) -> Result<()> {
        let item = self
            .get_mut(id)
            .ok_or_else(|| Error::InvalidAnnotation(format!("annotation not found: {id}")))?;
        if item.deleted {
            return Err(Error::InvalidAnnotation(format!(
                "annotation is deleted: {id}"
            )));
        }
        item.status = status;
        item.modified_at = modified_at.to_string();
        Ok(())
    }

    /// 软删批注：只置标记并更新 `modified_at`，数据保留占位。
    /// 已软删的批注重复调用为无操作（不报错、不改时间）；批注不存在时报错。
    pub fn soft_delete(&mut self, id: &str, modified_at: &str) -> Result<()> {
        let item = self
            .get_mut(id)
            .ok_or_else(|| Error::InvalidAnnotation(format!("annotation not found: {id}")))?;
        if !item.deleted {
            item.deleted = true;
            item.modified_at = modified_at.to_string();
        }
        Ok(())
    }
}

fn capture_anchor_json(
    doc_path: &Path,
    locator_json: &str,
    start_char: u32,
    end_char: u32,
    format: &str,
) -> Result<String> {
    let locator: StructuredLocator = serde_json::from_str(locator_json)?;
    let document = crate::parse_path(doc_path)?;
    let anchor = match format {
        "docx" => Anchor::Docx(DocxAnchor::capture(
            &document, &locator, start_char, end_char,
        )?),
        "xlsx" => Anchor::Xlsx(XlsxAnchor::capture(
            &document, &locator, start_char, end_char,
        )?),
        "pptx" => Anchor::Pptx(PptxAnchor::capture(
            &document, &locator, start_char, end_char,
        )?),
        other => {
            return Err(Error::InvalidAnnotation(format!(
                "unsupported anchor format: {other}"
            )));
        }
    };
    Ok(serde_json::to_string(&anchor)?)
}

/// 读取批注 sidecar 文件并返回其 JSON；文件不存在时返回空 sidecar JSON，
/// 文件损坏或 schema 版本高于当前支持版本时返回错误。
pub fn annotation_sidecar_load_to_json(sidecar_path: &Path) -> Result<String> {
    match AnnotationSidecar::load_path(sidecar_path) {
        Ok(sidecar) => sidecar.to_json(),
        Err(Error::Io(err)) if err.kind() == std::io::ErrorKind::NotFound => {
            AnnotationSidecar::new(None).to_json()
        }
        Err(err) => Err(err),
    }
}

/// 校验 sidecar JSON 后原子写回指定路径。
pub fn annotation_sidecar_save_from_json(sidecar_path: &Path, sidecar_json: &str) -> Result<()> {
    let sidecar = AnnotationSidecar::from_json(sidecar_json)?;
    sidecar.save_path(sidecar_path)
}

/// 在 DOCX 文档上按结构化定位捕获批注锚点并返回 JSON。
pub fn annotation_capture_docx_to_json(
    doc_path: &Path,
    locator_json: &str,
    start_char: u32,
    end_char: u32,
) -> Result<String> {
    capture_anchor_json(doc_path, locator_json, start_char, end_char, "docx")
}

/// 在 XLSX 文档上按结构化定位捕获批注锚点并返回 JSON。
pub fn annotation_capture_xlsx_to_json(
    doc_path: &Path,
    locator_json: &str,
    start_char: u32,
    end_char: u32,
) -> Result<String> {
    capture_anchor_json(doc_path, locator_json, start_char, end_char, "xlsx")
}

/// 在 PPTX 文档上按结构化定位捕获批注锚点并返回 JSON。
pub fn annotation_capture_pptx_to_json(
    doc_path: &Path,
    locator_json: &str,
    start_char: u32,
    end_char: u32,
) -> Result<String> {
    capture_anchor_json(doc_path, locator_json, start_char, end_char, "pptx")
}

/// 构造并校验 PDF 几何锚点并返回 JSON；不解析任何文档。
pub fn annotation_pdf_anchor_to_json(
    page_index: u32,
    rects_json: &str,
    quote: &str,
) -> Result<String> {
    let rects: Vec<[f32; 4]> = serde_json::from_str(rects_json)?;
    let anchor = PdfAnchor::new(page_index, rects, quote)?;
    Ok(serde_json::to_string(&Anchor::Pdf(anchor))?)
}

/// 向 sidecar JSON 插入一条批注并返回更新后的完整 sidecar JSON。
pub fn annotation_insert_json(sidecar_json: &str, annotation_json: &str) -> Result<String> {
    let mut sidecar = AnnotationSidecar::from_json(sidecar_json)?;
    let annotation: Annotation = serde_json::from_str(annotation_json)?;
    sidecar.insert(annotation)?;
    sidecar.to_json()
}

/// 更新指定批注的正文与修改时间并返回更新后的完整 sidecar JSON。
pub fn annotation_update_body_json(
    sidecar_json: &str,
    id: &str,
    body: &str,
    modified_at: &str,
) -> Result<String> {
    let mut sidecar = AnnotationSidecar::from_json(sidecar_json)?;
    sidecar.update_body(id, body, modified_at)?;
    sidecar.to_json()
}

/// 向指定批注追加一条回复并返回更新后的完整 sidecar JSON。
pub fn annotation_reply_json(sidecar_json: &str, id: &str, reply_json: &str) -> Result<String> {
    let mut sidecar = AnnotationSidecar::from_json(sidecar_json)?;
    let reply: Reply = serde_json::from_str(reply_json)?;
    sidecar.reply_to(id, reply)?;
    sidecar.to_json()
}

/// 设置批注状态（仅接受 `"resolved"` 与 `"open"`）并返回更新后的完整 sidecar JSON。
pub fn annotation_set_status_json(
    sidecar_json: &str,
    id: &str,
    status: &str,
    modified_at: &str,
) -> Result<String> {
    let mut sidecar = AnnotationSidecar::from_json(sidecar_json)?;
    match status {
        "resolved" => sidecar.resolve(id, modified_at)?,
        "open" => sidecar.reopen(id, modified_at)?,
        other => {
            return Err(Error::InvalidAnnotation(format!(
                "unknown annotation status: {other}"
            )));
        }
    }
    sidecar.to_json()
}

/// 软删指定批注（重复软删为无操作）并返回更新后的完整 sidecar JSON。
pub fn annotation_soft_delete_json(
    sidecar_json: &str,
    id: &str,
    modified_at: &str,
) -> Result<String> {
    let mut sidecar = AnnotationSidecar::from_json(sidecar_json)?;
    sidecar.soft_delete(id, modified_at)?;
    sidecar.to_json()
}

/// 对 sidecar 内全部批注执行批量重定位（文档只解析一次）并返回结果数组 JSON。
pub fn annotations_relocate_to_json(doc_path: &Path, sidecar_json: &str) -> Result<String> {
    let document = crate::parse_path(doc_path)?;
    let sidecar = AnnotationSidecar::from_json(sidecar_json)?;
    let results = relocate_sidecar_annotations(&sidecar, &document);
    Ok(serde_json::to_string(&results)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_step_migration_updates_schema_version_per_step() -> Result<()> {
        let input: serde_json::Value = serde_json::json!({ "annotations": [] });
        let mut seen_steps = Vec::new();
        let migrated = migrate_to_version(input, 2, |mut value, from| {
            let current = value.get("schema_version").and_then(|v| v.as_u64());
            seen_steps.push((from, current));
            match from {
                0 => migrate_0_to_1(value),
                1 => {
                    if let Some(root) = value.as_object_mut() {
                        root.insert("step2".to_string(), serde_json::Value::from(true));
                    }
                    Ok(value)
                }
                _ => Err(Error::InvalidAnnotation(format!("unexpected step {from}"))),
            }
        })?;
        assert_eq!(seen_steps, vec![(0, None), (1, Some(1))]);
        assert_eq!(
            migrated.get("schema_version").and_then(|v| v.as_u64()),
            Some(2)
        );
        assert_eq!(migrated.get("step2").and_then(|v| v.as_bool()), Some(true));
        Ok(())
    }
}
