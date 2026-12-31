#[cfg(feature = "annotations")]
pub mod annotations;
#[cfg(all(
    feature = "charts",
    any(feature = "docx", feature = "xlsx", feature = "pptx")
))]
mod chart;
#[cfg(feature = "csv")]
mod csv;
#[cfg(feature = "docx")]
mod docx;
pub mod limits;
mod metadata;
pub mod model;
#[cfg(any(feature = "docx", feature = "pptx", feature = "xlsx"))]
pub(crate) mod numbering;
mod package;
mod package_cache;
mod parse_cache;
#[cfg(any(feature = "pptx", feature = "docx", feature = "xlsx"))]
mod pptx;
#[cfg(feature = "search")]
pub mod search;
pub mod spreadsheet;
#[cfg(feature = "csv")]
mod text_encoding;
#[cfg(any(
    feature = "xlsx",
    all(feature = "charts", any(feature = "docx", feature = "pptx"))
))]
mod xlsx;
mod xml;
mod zip_directory;

#[cfg(feature = "annotations")]
pub use annotations::{
    annotation_capture_docx_to_json, annotation_capture_pptx_to_json,
    annotation_capture_xlsx_to_json, annotation_insert_json, annotation_pdf_anchor_to_json,
    annotation_reply_json, annotation_set_status_json, annotation_sidecar_load_to_json,
    annotation_sidecar_save_from_json, annotation_soft_delete_json, annotation_update_body_json,
    annotations_relocate_to_json, relocate_docx_anchor, relocate_pptx_anchor,
    relocate_sidecar_annotations, relocate_xlsx_anchor, Anchor, AnchorRegion, AnchorRelocation,
    Annotation, AnnotationFilter, AnnotationKind, AnnotationSidecar, AnnotationStatus, DocxAnchor,
    LocatorExtension, PdfAnchor, PptxAnchor, Relocation, RelocationStatus, Reply,
    SidecarRelocation, StructuredLocator, XlsxAnchor, MAX_PDF_QUOTE_CHARS,
    MAX_RELOCATION_CANDIDATES, PDF_COORD_ORIGIN, PDF_COORD_SPACE, PDF_COORD_UNIT,
    SIDECAR_SCHEMA_VERSION,
};
pub use limits::{LimitError, LimitKind, ParseLimits};
pub use package::Package;
#[cfg(feature = "search")]
pub use search::{
    prewarm_search_index, search_document, search_document_with_options, search_path,
    search_path_to_json, search_path_with_options, search_path_with_options_to_json, SearchOptions,
    MAX_CACHED_SEARCH_INDEXES, MAX_CACHED_SEARCH_INDEX_BYTES, MAX_CACHED_SEARCH_INDEX_ENTRIES,
    MAX_SEARCH_MATCHES,
};
use std::io::{Read, Seek};
use std::path::Path;

pub const MEDIA_PART_LIMIT: u64 = 16 * 1024 * 1024; // 16 MiB

/// 解析范围的粗粒度声明。完整解析用于打开预览，首屏/元数据范围用于列表与封面，
/// 避免「只读页数」或「只画第一页」承担整篇文档的解析成本。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    /// 完整解析：全部幻灯片、全部工作表、DOCX 全部正文块
    Full,
    /// 首屏解析：PPTX 只渲染首张幻灯片，XLSX 只解析首个工作表，DOCX 只解析首屏块
    FirstViewport,
}

impl Scope {
    /// DOCX 首屏解析的正文块预算。按 14pt 行高与 6pt 段后距推算，约 40 块足以铺满一张 A4 首页，
    /// 再多不改变封面像素，只增加排版时间。
    #[cfg(feature = "docx")]
    const FIRST_VIEWPORT_BLOCKS: usize = 40;

    /// 该范围下 DOCX 允许解析的正文块数量；`None` 表示不设额外预算
    #[cfg(feature = "docx")]
    pub(crate) fn block_budget(self) -> Option<usize> {
        match self {
            Self::Full => None,
            Self::FirstViewport => Some(Self::FIRST_VIEWPORT_BLOCKS),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid Office ZIP: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("Invalid Office XML: {0}")]
    Xml(#[from] roxmltree::Error),
    #[error("{0}")]
    Invalid(&'static str),
    #[error("{0}")]
    Limit(&'static str),
    #[error("{0}")]
    LimitExceeded(#[from] limits::LimitError),
    #[error("Missing package part: {0}")]
    MissingPart(String),
    #[error("Document serialization failed: {0}")]
    Json(#[from] serde_json::Error),
    #[error(
        "Annotation sidecar schema version {found} is newer than the supported version {supported}"
    )]
    UnsupportedSidecarVersion { found: u32, supported: u32 },
    #[error("Invalid annotation data: {0}")]
    InvalidAnnotation(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// 解析完整文档模型。默认不构建全文检索索引；索引会在首次搜索时按需建立。
pub fn parse_path(path: &Path) -> Result<model::Document> {
    parse_path_scoped(path, Scope::Full)
}

/// 以指定限额解析完整文档模型（见 [`ParseLimits`]）。默认入口 [`parse_path`]
/// 等价于传入 [`ParseLimits::default`]，其默认值与既有硬编码安全边界一致。
pub fn parse_path_with_limits(path: &Path, limits: ParseLimits) -> Result<model::Document> {
    parse_path_scoped_with_limits(path, Scope::Full, limits)
}

/// 按指定范围从磁盘路径解析文档（支持 OOXML 与 `.csv` / `.tsv`）
fn parse_path_scoped(path: &Path, scope: Scope) -> Result<model::Document> {
    parse_path_scoped_with_limits(path, scope, ParseLimits::default())
}

fn parse_path_scoped_with_limits(
    path: &Path,
    scope: Scope,
    limits: ParseLimits,
) -> Result<model::Document> {
    #[cfg(feature = "csv")]
    if let Some(delimited_kind) = csv::detect_path_kind(path) {
        let mut file = std::fs::File::open(path)?;
        if !csv::has_zip_signature(&mut file)? {
            return csv::parse_file(file, path, delimited_kind, scope, limits);
        }
        return parse_reader_scoped_with_limits(file, scope, limits);
    }
    parse_reader_scoped_with_limits(std::fs::File::open(path)?, scope, limits)
}

/// 以指定限额解析文档并序列化为 JSON。
///
/// 注意：本入口不走解析结果缓存——缓存键（路径 + 大小 + 修改时间 + 范围）
/// 不含限额，复用默认限额的结果会绕过调用方收紧的上限。
pub fn parse_path_with_limits_to_json(path: &Path, limits: ParseLimits) -> Result<String> {
    let document = parse_path_with_limits(path, limits)?;
    let json = serde_json::to_string(&document)?;
    drop(document);
    Ok(json)
}

pub fn parse_path_to_json(path: &Path) -> Result<String> {
    let document = parse_path(path)?;
    let json = serde_json::to_string(&document)?;
    drop(document);
    Ok(json)
}

/// 按指定范围解析文件，并在解析结果缓存中复用上次结果。
///
/// 同一文件连续执行「元数据 → 缩略图 → 打开预览」时，缓存以 路径 + 大小 + 修改时间 + 范围
/// 作为键命中，跳过重复的 ZIP 解压、XML 解析与 JSON 序列化。
pub fn parse_path_scoped_to_json(path: &Path, scope: Scope) -> Result<String> {
    parse_cache::cached_json(path, parse_cache::Family::Document(scope), || {
        let document = parse_path_scoped(path, scope)?;
        let json = serde_json::to_string(&document)?;
        drop(document);
        Ok(json)
    })
}

/// 轻量元数据速读：只读取格式与页数所需的部件，输出与完整解析同形的空壳模型
pub fn metadata_path_to_json(path: &Path) -> Result<String> {
    parse_cache::cached_json(path, parse_cache::Family::Metadata, || {
        #[cfg(feature = "csv")]
        let document = if csv::detect_path_kind(path).is_some() {
            let mut file = std::fs::File::open(path)?;
            if !csv::has_zip_signature(&mut file)? {
                csv::metadata_file(file, path)?
            } else {
                let mut package = Package::new(file)?;
                metadata::read(&mut package)?
            }
        } else {
            let mut package = Package::new(std::fs::File::open(path)?)?;
            metadata::read(&mut package)?
        };
        #[cfg(not(feature = "csv"))]
        let document = {
            let mut package = Package::new(std::fs::File::open(path)?)?;
            metadata::read(&mut package)?
        };
        Ok(serde_json::to_string(&document)?)
    })
}

pub fn parse_reader(reader: impl Read + Seek + Send + 'static) -> Result<model::Document> {
    parse_reader_scoped(reader, Scope::Full)
}

/// 以指定限额从 reader 解析完整文档模型。
pub fn parse_reader_with_limits(
    reader: impl Read + Seek + Send + 'static,
    limits: ParseLimits,
) -> Result<model::Document> {
    parse_reader_scoped_with_limits(reader, Scope::Full, limits)
}

/// 按指定范围从 reader 解析，供测试与无文件场景使用
pub fn parse_reader_scoped(
    reader: impl Read + Seek + Send + 'static,
    scope: Scope,
) -> Result<model::Document> {
    parse_reader_scoped_with_limits(reader, scope, ParseLimits::default())
}

fn parse_reader_scoped_with_limits(
    reader: impl Read + Seek + Send + 'static,
    scope: Scope,
    limits: ParseLimits,
) -> Result<model::Document> {
    let mut package = Package::new_with_limits(reader, limits)?;
    parse_package(&mut package, scope)
}

pub(crate) fn parse_package(package: &mut Package, scope: Scope) -> Result<model::Document> {
    let _ = scope;
    let part = package
        .related_by_type("", "officeDocument")?
        .ok_or(Error::Invalid(
            "Only DOCX, PPTX and XLSX packages are supported",
        ))?;
    let root = package.xml(&part)?;
    let document = match root.name.as_str() {
        "document" => {
            #[cfg(feature = "docx")]
            {
                docx::parse(package, &part, scope)
            }
            #[cfg(not(feature = "docx"))]
            {
                Err(Error::Invalid("DOCX support is disabled in this build"))
            }
        }
        "presentation" => {
            #[cfg(feature = "pptx")]
            {
                pptx::parse(package, &part, scope)
            }
            #[cfg(not(feature = "pptx"))]
            {
                Err(Error::Invalid("PPTX support is disabled in this build"))
            }
        }
        "workbook" => {
            #[cfg(feature = "xlsx")]
            {
                xlsx::parse(package, &part, scope)
            }
            #[cfg(not(feature = "xlsx"))]
            {
                Err(Error::Invalid("XLSX support is disabled in this build"))
            }
        }
        _ => Err(Error::Invalid("Only DOCX, PPTX and XLSX are supported")),
    }?;
    // 图片像素计量在各格式的图形解析路径中累计（部分路径只能返回 Option，
    // 无法即时传播错误），超限错误延迟到解析收尾统一抛出，保证干净失败。
    package.check_image_pixels()?;
    Ok(document)
}

/// 从指定文档包中安全读取指定部件（如内嵌图片等媒体资源），采用默认 16 MiB 单部件限制
pub fn read_part(path: &Path, part: &str) -> Result<Vec<u8>> {
    read_part_limited(path, part, MEDIA_PART_LIMIT)
}

/// 从指定文档包中受控读取指定部件，校验单部件上限并在全局 Package 缓存中累计跟踪 256 MiB 解压预算
pub fn read_part_limited(path: &Path, part: &str, limit: u64) -> Result<Vec<u8>> {
    package_cache::read_part(path, part, limit)
}

/// 清空当前已打开的文档包缓存、ZIP 索引句柄、检索文本缓存与解析结果缓存
pub fn clear_package_cache() {
    package_cache::clear();
    #[cfg(feature = "search")]
    search::clear_cache();
    parse_cache::clear();
}

/// 从全局 Package 缓存、检索文本缓存与解析结果缓存中精准淘汰指定路径
pub fn evict_package_cache(path: &Path) {
    package_cache::evict(path);
    #[cfg(feature = "search")]
    search::evict_cache(path);
    parse_cache::evict(path);
}
