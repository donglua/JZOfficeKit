pub use crate::spreadsheet::{Cell, CellCf, CellRange, CellStyle, CfIcon, DataBar, Sheet};
use serde::Serialize;

/// 当前跨语言模型版本，需与 Android `DocumentDecoder` 及鸿蒙 `NativeCore` / `OfficeModel` 的校验值同步
pub const fn schema_version() -> u32 {
    9
}

#[derive(Debug, Clone, Serialize)]
pub enum Kind {
    DOCX,
    PPTX,
    XLSX,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
pub enum ElementType {
    #[default]
    TEXT,
    IMAGE,
    RECT,
    ELLIPSE,
    LINE,
    TABLE,
    PATH,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "op", content = "points", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PathCommand {
    Move([f32; 2]),
    Line([f32; 2]),
    Quad([f32; 4]),
    Cubic([f32; 6]),
    Close,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Path {
    pub fill: bool,
    pub stroke: bool,
    pub commands: Vec<PathCommand>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GradientFill {
    pub colors: Vec<u32>,
    pub positions: Vec<f32>,
    pub points: [f32; 4],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<[f32; 6]>,
    #[serde(skip_serializing)]
    pub angle: f32,
    #[serde(skip_serializing)]
    pub scaled: bool,
    #[serde(skip_serializing)]
    pub in_slide_space: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VertAlign {
    #[default]
    Baseline,
    Superscript,
    Subscript,
}

impl VertAlign {
    #[must_use]
    pub const fn is_baseline(&self) -> bool {
        matches!(self, Self::Baseline)
    }
}

pub fn is_false(v: &bool) -> bool {
    !*v
}

pub fn is_zero_f32(v: &f32) -> bool {
    *v == 0.0
}

pub fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}

pub fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

#[must_use]
pub const fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

#[derive(Debug, Clone, Copy, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WrapMode {
    #[default]
    Inline,
    Square,
    Tight,
    Through,
    TopAndBottom,
    None,
}

impl WrapMode {
    #[must_use]
    pub const fn is_inline(&self) -> bool {
        matches!(self, Self::Inline)
    }
}

/// DOCX 浮动锚点的水平定位参照模式（保持 schemaVersion = 9 的可选增强字段）
#[derive(Debug, Clone, Copy, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AnchorHRelative {
    /// `x` 已换算为页面坐标（默认值，不序列化）
    #[default]
    Page,
    /// `x` 为相对锚点字符行内 X 位置的偏移（pt，可为负）
    Character,
}

impl AnchorHRelative {
    #[must_use]
    pub const fn is_page(&self) -> bool {
        matches!(self, Self::Page)
    }
}

/// DOCX 浮动锚点的垂直定位参照模式（保持 schemaVersion = 9 的可选增强字段）
#[derive(Debug, Clone, Copy, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AnchorVRelative {
    /// `y` 为相对锚点段落顶部的偏移（pt，可为负；默认值，不序列化）
    #[default]
    Paragraph,
    /// `y` 为相对页面顶部的绝对坐标（pt，可为负）
    Page,
    /// `y` 为相对锚点字符所在行顶部的偏移（pt，可为负）
    Line,
}

impl AnchorVRelative {
    #[must_use]
    pub const fn is_paragraph(&self) -> bool {
        matches!(self, Self::Paragraph)
    }
}

/// 判断单个字符是否属于东亚文字范围（CJK 表意文字、假名、谚文及全角符号）
#[must_use]
pub const fn is_east_asian_char(c: char) -> bool {
    matches!(
        c,
        '\u{2E80}'..='\u{9FFF}'
            | '\u{AC00}'..='\u{D7AF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{FE30}'..='\u{FE4F}'
            | '\u{FF00}'..='\u{FFEF}'
    )
}

pub fn contains_east_asian(text: &str) -> bool {
    text.chars().any(is_east_asian_char)
}

pub fn infer_font_weight(font_face: &str) -> u16 {
    let lower = font_face.to_ascii_lowercase();
    let normalized = lower.replace([' ', '-', '_'], "");
    if normalized.contains("thin") || normalized.contains("hairline") {
        100
    } else if normalized.contains("extralight") || normalized.contains("ultralight") {
        200
    } else if normalized.contains("demilight") || normalized.contains("light") {
        300
    } else if normalized.contains("medium") {
        500
    } else if normalized.contains("semibold") || normalized.contains("demibold") {
        600
    } else if normalized.contains("extrabold")
        || normalized.contains("ultrabold")
        || normalized.contains("heavy")
    {
        800
    } else if normalized.contains("black") {
        900
    } else {
        0
    }
}

#[derive(Debug, Clone, Copy, Serialize, Default, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum VerticalAlignment {
    #[default]
    Top,
    Center,
    Bottom,
}

/// 表格单元格单条边框（跨平台 JSON 协议，字段采用 camelCase）。
/// `color` 为 ARGB，`width` 单位为 point；当边被隐藏（`w:val="none" | "nil"`）时两者均为 0。
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CellBorder {
    pub color: u32,
    pub width: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Default, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LineSpacingRule {
    #[default]
    Auto,
    Exact,
    AtLeast,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct ImageCrop {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub schema_version: u32,
    pub kind: Kind,
    pub width: f32,
    /// DOCX 页面高度（点），来自 sectPr/pgSz@h，缺省为 0（平台层按默认比例回退）
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub page_height: f32,
    pub pages: Vec<Page>,
    pub blocks: Vec<Element>,
    pub warnings: Vec<String>,
    pub sheets: Vec<Sheet>,
    pub cell_styles: Vec<CellStyle>,
    /// DOCX 页眉内容块（来自 headerReference 关联的 header*.xml），为空时不序列化
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub header_blocks: Vec<Element>,
    /// DOCX 页脚内容块（来自 footerReference 关联的 footer*.xml），为空时不序列化
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub footer_blocks: Vec<Element>,
    /// 页眉距页面顶部的距离（点），来自 sectPr/pgMar@header
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub header_distance: f32,
    /// 页脚距页面底部的距离（点），来自 sectPr/pgMar@footer
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub footer_distance: f32,
    /// 页边距（点），来自 sectPr/pgMar
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub margin_top: f32,
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub margin_bottom: f32,
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub margin_left: f32,
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub margin_right: f32,
    /// DOCX 正文大纲目录（来自 `Heading 1~6` / `w:outlineLvl`），为空时不序列化
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<OutlineItem>,
}

/// DOCX 大纲目录项（跨平台 JSON 协议，字段采用 camelCase）
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OutlineItem {
    /// 标题纯文本（已折叠空白并截断至 256 UTF-16 码元）
    pub title: String,
    /// 大纲层级：1..=6 对应 H1..H6
    pub level: u8,
    /// 目标正文块在 `document.blocks` 中的索引（0-based）
    pub block_index: u32,
}

impl Document {
    pub fn new(kind: Kind) -> Self {
        Self {
            schema_version: schema_version(),
            kind,
            width: 595.0,
            page_height: 0.0,
            pages: Vec::new(),
            blocks: Vec::new(),
            warnings: Vec::new(),
            sheets: Vec::new(),
            cell_styles: Vec::new(),
            header_blocks: Vec::new(),
            footer_blocks: Vec::new(),
            header_distance: 0.0,
            footer_distance: 0.0,
            margin_top: 0.0,
            margin_bottom: 0.0,
            margin_left: 0.0,
            margin_right: 0.0,
            outline: Vec::new(),
        }
    }

    pub fn warn(&mut self, message: &str) {
        if self.warnings.len() < 100 && !self.warnings.iter().any(|s| s == message) {
            self.warnings.push(message.to_owned());
        }
    }

    /// 在当前文档模型中执行大小写不敏感的全文检索
    #[cfg(feature = "search")]
    #[must_use]
    pub fn search(&self, query: &str) -> Vec<SearchMatch> {
        crate::search::search_document(self, query)
    }

    /// 以指定选项（大小写敏感 / 整词）在本文档模型中全文检索
    #[cfg(feature = "search")]
    pub fn search_with_options(
        &self,
        query: &str,
        options: crate::search::SearchOptions,
    ) -> Vec<SearchMatch> {
        crate::search::search_document_with_options(self, query, options)
    }
}

/// DOCX 文本区域。页眉、正文、页脚在文档模型中是三个独立块列表，
/// 批注锚点仅凭合并流序号无法还原区域归属，故单独声明。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TextRegion {
    /// 页眉块列表（`headerBlocks`）
    Header,
    /// 正文块列表（`blocks`）
    Body,
    /// 页脚块列表（`footerBlocks`）
    Footer,
}

/// 全文检索单条命中结果（跨平台 JSON 协议，字段采用 camelCase）
///
/// 语义位置契约（0.23 批注锚点直接复用本结构定位，不得另建一套坐标）：
/// 一条命中由「页/工作表序号 + 元素定位 + 段落序号 + 字符区间」唯一定位到
/// 段落文本区间，不依赖页码与几何矩形——
/// - DOCX：`region` 指明页眉/正文/页脚，`block_index` 为该区域块列表内序号，
///   `element_index` 为三区合并流序号（与平台层既有高亮协议一致，两者互为换算）；
/// - PPTX：`page_index` 为幻灯片序号，`element_index` 为该页形状序号；
/// - XLSX：`page_index` 为工作表序号，`row`/`column` 为单元格坐标；
/// - `start_char`/`end_char` 是命中在渲染段落文本（含 bullet 前缀）中的
///   UTF-16 码元区间，与平台层渲染文本的高亮坐标系一致，锚点存取同一区间
///   即可在重新解析后稳定重定位。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchMatch {
    /// 页或工作表索引（0-based：DOCX 固定为 0，PPTX 为幻灯片序号，XLSX 为工作表序号）
    pub page_index: u32,
    /// 元素索引（0-based：DOCX 为 headerBlocks + blocks + footerBlocks 合并流序号，PPTX 为 page.elements 序号，XLSX 为 sheet.cells 序号）
    pub element_index: u32,
    /// 文本区域（仅 DOCX 存在；PPTX 与 XLSX 省略此字段）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<TextRegion>,
    /// 区域内块序号（0-based，仅 DOCX 存在，与 `region` 成对出现）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_index: Option<u32>,
    /// 段落索引（0-based：普通文本块在 element.paragraphs 中的序号，表格单元格在 rows[row][column] 中的序号，XLSX 固定为 0）
    pub paragraph_index: u32,
    /// 表格或电子表格中的行号（0-based，仅 TABLE 元素与 XLSX 单元格存在）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row: Option<u32>,
    /// 表格或电子表格中的列号（0-based，仅 TABLE 元素与 XLSX 单元格存在）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    /// 命中文本在渲染段落（含 bullet 前缀）或单元格文本中的起始 UTF-16 码元偏移（0-based，包含）
    pub start_char: u32,
    /// 命中文本在渲染段落（含 bullet 前缀）或单元格文本中的结束 UTF-16 码元偏移（0-based，不包含）
    pub end_char: u32,
    /// 命中位置前后的上下文摘要文本
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page {
    pub width: f32,
    pub height: f32,
    pub background: u32,
    pub elements: Vec<Element>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Element {
    #[serde(rename = "type")]
    pub kind: ElementType,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(skip_serializing)]
    pub rotation: f32,
    /// PPTX local-to-slide drawing matrix, including position, rotation and flips.
    pub transform: [f32; 6],
    #[serde(skip_serializing)]
    pub flip_h: bool,
    #[serde(skip_serializing)]
    pub flip_v: bool,
    pub padding: f32,
    pub fill: u32,
    pub stroke: u32,
    pub stroke_width: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing)]
    pub image_crop: Option<ImageCrop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_bounds: Option<[f32; 4]>,
    pub vertical_alignment: VerticalAlignment,
    pub text_wrap: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paragraphs: Vec<Paragraph>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Vec<Vec<Paragraph>>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub column_widths: Vec<f32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub merges: Vec<CellRange>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cell_fills: Vec<Vec<u32>>,
    /// 单元格垂直对齐矩阵：0 顶部、1 垂直居中、2 底部。
    /// 为空表示表格没有显式 vAlign，平台层沿用垂直居中行为。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cell_valigns: Vec<Vec<u8>>,
    /// 单元格四边边框矩阵，每项为 `[top, right, bottom, left]`。
    /// 为空表示全表为均匀网格框，由 `stroke` / `stroke_width` 承担统一绘制。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cell_borders: Vec<Vec<[CellBorder; 4]>>,
    /// 表格各行最小高度（单位 point），长度与 `rows` 一致；为空表示沿用平台默认 20pt。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub row_heights: Vec<f32>,
    /// 单元格四边内边距矩阵，每项为 `[top, right, bottom, left]`（单位 point）。
    /// 为空表示全表沿用平台默认 `[5.0, 5.0, 5.0, 5.0]`。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cell_paddings: Vec<Vec<[f32; 4]>>,
    /// 虚线描边点线序列，单位为 point，按“实线长度、间隔长度”成对循环；为空表示实线。
    /// 由 `a:prstDash` 在 `core` 层换算，平台层直接用于 `DashPathEffect` / `setLineDash`。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stroke_dash: Vec<f32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<Path>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_gradient: Option<GradientFill>,
    #[serde(skip_serializing_if = "WrapMode::is_inline")]
    pub wrap_mode: WrapMode,
    #[serde(skip_serializing_if = "is_zero_u8")]
    pub horizontal_align: u8,
    #[serde(skip_serializing_if = "is_false")]
    pub behind_doc: bool,
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub dist_top: f32,
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub dist_bottom: f32,
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub dist_left: f32,
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub dist_right: f32,
    /// DOCX 浮动锚点水平参照模式（默认 Page 表示 `x` 已为页面坐标，不序列化）
    #[serde(skip_serializing_if = "AnchorHRelative::is_page")]
    pub anchor_h_relative: AnchorHRelative,
    /// DOCX 浮动锚点垂直参照模式（默认 Paragraph 表示 `y` 相对锚点段落顶部，不序列化）
    #[serde(skip_serializing_if = "AnchorVRelative::is_paragraph")]
    pub anchor_v_relative: AnchorVRelative,
    /// DOCX 浮动锚点在紧随其后的锚点段落中的 UTF-16 字符偏移（仅按字符/行相对定位时写入）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_char_offset: Option<u32>,
    /// 元素级超链接目标（外部白名单 URL 或 `#slide:` / `#block:` / `#sheet:` 内部跳转）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// DOCX 段前强制换页标记（来自 `w:pageBreakBefore` 或 `<w:br w:type="page"/>`），为 false 时不序列化
    #[serde(skip_serializing_if = "is_false")]
    pub page_break_before: bool,
}

impl Default for Element {
    fn default() -> Self {
        Self {
            kind: ElementType::TEXT,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            rotation: 0.0,
            transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            flip_h: false,
            flip_v: false,
            padding: 4.0,
            fill: 0,
            stroke: 0,
            stroke_width: 1.0,
            image: None,
            image_crop: None,
            image_bounds: None,
            vertical_alignment: VerticalAlignment::Top,
            text_wrap: true,
            paragraphs: Vec::new(),
            rows: Vec::new(),
            column_widths: Vec::new(),
            merges: Vec::new(),
            cell_fills: Vec::new(),
            cell_valigns: Vec::new(),
            cell_borders: Vec::new(),
            row_heights: Vec::new(),
            cell_paddings: Vec::new(),
            stroke_dash: Vec::new(),
            paths: Vec::new(),
            fill_gradient: None,
            wrap_mode: WrapMode::Inline,
            horizontal_align: 0,
            behind_doc: false,
            dist_top: 0.0,
            dist_bottom: 0.0,
            dist_left: 0.0,
            dist_right: 0.0,
            anchor_h_relative: AnchorHRelative::Page,
            anchor_v_relative: AnchorVRelative::Paragraph,
            anchor_char_offset: None,
            link: None,
            page_break_before: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Paragraph {
    pub runs: Vec<Run>,
    pub alignment: u8,
    pub before: f32,
    pub after: f32,
    pub indent: f32,
    pub right_indent: f32,
    pub first_line_indent: f32,
    pub line_spacing_rule: LineSpacingRule,
    pub line_spacing: f32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub bullet: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_width: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_height: Option<f32>,
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub background: u32,
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub border_top: u32,
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub border_bottom: u32,
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub border_left: u32,
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub border_right: u32,
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub border_width: f32,
}

impl Default for Paragraph {
    fn default() -> Self {
        Self {
            runs: Vec::new(),
            alignment: 0,
            before: 0.0,
            after: 6.0,
            indent: 0.0,
            right_indent: 0.0,
            first_line_indent: 0.0,
            line_spacing_rule: LineSpacingRule::Auto,
            line_spacing: 1.0,
            bullet: String::new(),
            image: None,
            image_width: None,
            image_height: None,
            background: 0,
            border_top: 0,
            border_bottom: 0,
            border_left: 0,
            border_right: 0,
            border_width: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Run {
    pub text: String,
    #[serde(rename = "fontFace", skip_serializing_if = "String::is_empty")]
    pub font_face: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub strike: bool,
    #[serde(rename = "vertAlign", skip_serializing_if = "VertAlign::is_baseline")]
    pub vert_align: VertAlign,
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub spacing: f32,
    #[serde(skip_serializing_if = "is_zero_u16")]
    pub weight: u16,
    pub color: u32,
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub background: u32,
    /// 文本段超链接目标（外部白名单 URL 或内部跳转标识）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

impl Default for Run {
    fn default() -> Self {
        Self {
            text: String::new(),
            font_face: String::new(),
            size: 12.0,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            vert_align: VertAlign::Baseline,
            spacing: 0.0,
            weight: 0,
            color: 0xff202124,
            background: 0,
            link: None,
        }
    }
}
