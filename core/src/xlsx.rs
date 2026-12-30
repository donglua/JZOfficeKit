#[cfg(feature = "xlsx")]
mod appearance;
#[cfg(feature = "xlsx")]
mod cells;
#[cfg(feature = "xlsx")]
mod colors;
#[cfg(feature = "xlsx")]
mod conditional;
#[cfg(feature = "xlsx")]
mod coordinates;
#[cfg_attr(not(feature = "xlsx"), allow(dead_code))]
mod dates;
#[cfg(feature = "xlsx")]
mod drawing;
mod format;
#[cfg(feature = "xlsx")]
mod styles;
#[cfg(feature = "xlsx")]
mod worksheet;

#[cfg(feature = "charts")]
pub(crate) use format::display as format_value;

#[cfg(feature = "xlsx")]
use crate::model::{Document, Kind};
#[cfg(feature = "xlsx")]
use crate::xml::Node;
#[cfg(feature = "xlsx")]
use crate::{Error, Package, Result};
#[cfg(feature = "xlsx")]
use styles::{Dxf, Style};

// 工作表行列上限已收敛到 ParseLimits（默认 10,000 行 / 256 列），见 core::limits。
#[cfg(feature = "xlsx")]
const MAX_STYLES: usize = 2_048;
#[cfg(feature = "xlsx")]
pub(crate) const MAX_SHEETS: usize = 32;
#[cfg(feature = "xlsx")]
const MAX_CELLS: usize = 50_000;
#[cfg(feature = "xlsx")]
const MAX_TEXT: usize = 8 * 1024 * 1024;
#[cfg(feature = "xlsx")]
const MAX_PATH_COMMANDS: usize = 100_000;

#[cfg(feature = "xlsx")]
#[derive(Default)]
struct Budget {
    cells: usize,
    text: usize,
    merges: usize,
    elements: usize,
    path_commands: usize,
}

#[cfg(feature = "xlsx")]
impl Budget {
    fn text_bytes(&mut self, bytes: usize) -> Result<()> {
        self.text += bytes;
        if self.text > MAX_TEXT {
            return Err(Error::Limit("XLSX text exceeds 8 MiB"));
        }
        Ok(())
    }

    fn text(&mut self, value: &str) -> Result<()> {
        self.text_bytes(value.len())
    }

    fn elements(&mut self, count: usize) -> Result<()> {
        self.elements += count;
        if self.elements > 5000 {
            return Err(Error::Limit("XLSX exceeds 5000 drawing elements"));
        }
        Ok(())
    }

    /// 自定义路径命令预算：防止多预设图形与 `custGeom` 堆叠造成光栅化放大攻击。
    fn path_commands(&mut self, count: usize) -> Result<()> {
        self.path_commands = self.path_commands.saturating_add(count);
        if self.path_commands > MAX_PATH_COMMANDS {
            return Err(Error::Limit("XLSX exceeds 100000 custom path commands"));
        }
        Ok(())
    }

    fn cell(&mut self) -> Result<()> {
        self.cells += 1;
        if self.cells > MAX_CELLS {
            return Err(Error::Limit("XLSX exceeds 50000 stored cells"));
        }
        Ok(())
    }
}

#[cfg(feature = "xlsx")]
struct Workbook {
    styles: Vec<Style>,
    /// 条件格式差分格式表，求值套用批次（A5）读取
    #[allow(dead_code)]
    dxfs: Vec<Dxf>,
    strings: Vec<String>,
    date1904: bool,
    theme: crate::pptx::colors::Theme,
    budget: Budget,
}

#[cfg(feature = "xlsx")]
pub(crate) fn parse(package: &mut Package, part: &str, scope: crate::Scope) -> Result<Document> {
    let root = package.xml(part)?;
    let mut document = Document::new(Kind::XLSX);
    let sheet_nodes = root
        .child("sheets")
        .ok_or(Error::Invalid("Missing XLSX sheets"))?;
    // 首屏只解析首个可见表、其余仅保留名称，总表数超限不拦截封面。
    if scope == crate::Scope::Full && sheet_nodes.named("sheet").count() > MAX_SHEETS {
        return Err(Error::Limit("XLSX exceeds 32 sheets"));
    }
    let theme = related_xml(package, part, "theme")?;
    let style_root = related_xml(package, part, "styles")?;
    let (styles, dxfs) = styles::parse(style_root.as_ref(), theme.as_ref(), &mut document)?;
    // 条件格式的颜色（主题色/索引色）与单元格样式共用同一套颜色解析上下文
    let colors = colors::Colors::new(
        theme.as_ref(),
        style_root
            .as_ref()
            .and_then(|root| root.child("colors"))
            .and_then(|colors| colors.child("indexedColors")),
    )?;
    document.cell_styles = styles.iter().map(|style| style.cell.clone()).collect();
    let chart_theme = crate::pptx::colors::Theme::from_node(theme.as_ref(), &mut document);
    let mut workbook = Workbook {
        styles,
        dxfs,
        strings: Vec::new(),
        date1904: root
            .child("workbookPr")
            .map_or(Ok(false), |n| boolean(n.attr("date1904"), false))?,
        theme: chart_theme,
        budget: Budget::default(),
    };
    if let Some(strings) = related_xml(package, part, "sharedStrings")? {
        if strings.name != "sst" {
            return Err(Error::Invalid("Invalid shared strings part"));
        }
        for node in strings.named("si") {
            if workbook.strings.len() >= MAX_CELLS {
                return Err(Error::Limit("XLSX exceeds 50000 shared strings"));
            }
            let text = rich_text(node);
            workbook.budget.text(&text)?;
            workbook.strings.push(text);
        }
    }
    let relationships = package.relationships(part)?;
    let mut names = std::collections::HashSet::new();
    // 首屏范围只解析首个可见工作表，其余工作表保留名称以便页数与切表栏仍可展示
    let first_viewport = scope == crate::Scope::FirstViewport;
    let mut parsed_sheets = 0_usize;
    for sheet in sheet_nodes.named("sheet") {
        let name = sheet.attr("name");
        if name.is_empty() || !names.insert(name.to_owned()) {
            return Err(Error::Invalid("Missing or duplicate XLSX sheet name"));
        }
        workbook.budget.text(name)?;
        match sheet.attr("state") {
            "hidden" | "veryHidden" => {
                document.warn("Hidden worksheets are not displayed");
                continue;
            }
            "" | "visible" => (),
            _ => return Err(Error::Invalid("Invalid worksheet visibility")),
        }
        let target = relationships
            .get(sheet.attr("r:id"))
            .ok_or(Error::Invalid("Missing worksheet relationship"))?;
        if first_viewport && parsed_sheets > 0 {
            // 首屏之外的工作表只保留名称与一格占位维度：页数与切表栏仍完整，但不读取其行列数据。
            // 平台层解码器要求行列维度非空（完整解析同样至少有 1 行 1 列），占位值不参与任何绘制。
            document.sheets.push(crate::spreadsheet::Sheet {
                name: name.to_owned(),
                row_heights: vec![15.0],
                column_widths: vec![48.0],
                cells: Vec::new(),
                merges: Vec::new(),
                elements: Vec::new(),
                frozen_rows: 0,
                frozen_columns: 0,
                geometry: Some(crate::spreadsheet::SheetGeometry::compute(
                    &crate::spreadsheet::Sheet {
                        name: name.to_owned(),
                        row_heights: vec![15.0],
                        column_widths: vec![48.0],
                        cells: Vec::new(),
                        merges: Vec::new(),
                        elements: Vec::new(),
                        frozen_rows: 0,
                        frozen_columns: 0,
                        geometry: None,
                    },
                )),
            });
            continue;
        }
        let node = package.xml(target)?;
        if node.name != "worksheet" {
            document.warn("Non-worksheet sheets are not supported");
            continue;
        }
        let mut parsed = worksheet::parse(
            package,
            target,
            &node,
            name,
            &mut workbook,
            &colors,
            &mut document,
        )?;
        parsed.geometry = Some(crate::spreadsheet::SheetGeometry::compute(&parsed));
        document.sheets.push(parsed);
        parsed_sheets += 1;
    }
    if document.sheets.is_empty() {
        return Err(Error::Invalid(
            "Workbook has no visible supported worksheets",
        ));
    }
    Ok(document)
}

#[cfg(feature = "xlsx")]
fn related_xml(package: &mut Package, source: &str, kind: &str) -> Result<Option<Node>> {
    match package.related_by_type(source, kind)? {
        Some(part) => package.xml(&part).map(Some),
        None => Ok(None),
    }
}

#[cfg(feature = "xlsx")]
fn boolean(value: &str, fallback: bool) -> Result<bool> {
    match value {
        "" => Ok(fallback),
        "1" | "true" => Ok(true),
        "0" | "false" => Ok(false),
        _ => Err(Error::Invalid("Invalid XLSX boolean")),
    }
}

#[cfg(feature = "xlsx")]
fn unsigned(value: &str) -> Result<u32> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::Invalid("Invalid XLSX integer"));
    }
    value
        .parse()
        .map_err(|_| Error::Invalid("Invalid XLSX integer"))
}

#[cfg(feature = "xlsx")]
fn dimension(value: &str, fallback: f32, maximum: f32) -> Result<f32> {
    if value.is_empty() {
        return Ok(fallback);
    }
    let value = value
        .parse::<f32>()
        .map_err(|_| Error::Invalid("Invalid XLSX dimension"))?;
    if !value.is_finite() || !(0.0..=maximum).contains(&value) {
        return Err(Error::Invalid("Invalid XLSX dimension"));
    }
    Ok(value)
}

#[cfg(feature = "xlsx")]
fn rich_text(node: &Node) -> String {
    let mut result = String::new();
    for child in &node.children {
        match child.name.as_str() {
            "t" => result.push_str(&child.text),
            "r" => {
                for text in child.named("t") {
                    result.push_str(&text.text);
                }
            }
            _ => (),
        }
    }
    result
}
