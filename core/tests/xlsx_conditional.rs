pub mod support;

use jz_office_core::parse_reader;
use std::io::Cursor;
use support::{
    package::{archive, TestResult},
    xlsx,
};

/// A1：解析期保留的内部数值口径——数值格为 <v> 原值、公式格为缓存值、
/// 日期格为序列号、布尔格为 1/0，百分比/千分位只影响显示文本不影响内部值；
/// 内部值不进入 JSON。
#[test]
fn internal_numeric_values_follow_cell_kinds() -> TestResult {
    let document = parse_reader(Cursor::new(archive(&xlsx::parts())?))?;
    let sheet = &document.sheets[0];
    let value = |row: u32, column: u32| {
        sheet
            .cells
            .iter()
            .find(|cell| cell.row == row && cell.column == column)
            .and_then(|cell| cell.value)
    };
    let text = |row: u32, column: u32| {
        sheet
            .cells
            .iter()
            .find(|cell| cell.row == row && cell.column == column)
            .map(|cell| cell.text.as_str())
    };
    // 千分位格：显示 1,234.50，内部值仍是原值 1234.5
    assert_eq!(value(1, 1), Some(1234.5));
    assert_eq!(text(1, 1), Some("1,234.50"));
    // 百分比格：显示 12.50%，内部值仍是原值 0.125（不是 12.5）
    assert_eq!(value(2, 1), Some(0.125));
    assert_eq!(text(2, 1), Some("12.50%"));
    // 日期格：内部值是序列号 45292
    assert_eq!(value(3, 1), Some(45292.0));
    assert_eq!(text(3, 1), Some("2024-01-01"));
    // 公式格：内部值是缓存值 2469，不重算
    assert_eq!(value(4, 1), Some(2469.0));
    // 布尔格：内部值 1/0
    assert_eq!(value(5, 1), Some(1.0));
    assert_eq!(text(5, 1), Some("TRUE"));
    // 文本格：无内部值
    assert_eq!(value(0, 0), None);
    // 内部值不序列化进 JSON
    let cell = sheet
        .cells
        .iter()
        .find(|cell| cell.row == 1 && cell.column == 1)
        .ok_or("missing cell")?;
    let json = serde_json::to_string(cell)?;
    assert!(!json.contains("value"), "internal value leaked: {json}");
    Ok(())
}

use jz_office_core::model::Document;
use support::package::replace;

/// A3 金样对账：cf-formula.xlsx 的 A1:A4（值 10/20/30/40）同时命中 dataBar 与两色
/// colorScale，条宽与填充色须与 oxpage 对同一输入的输出逐值一致。
#[test]
fn golden_fixture_databar_and_colorscale_match_oxpage() -> TestResult {
    let bytes = include_bytes!("fixtures/cf-formula.xlsx");
    let document = parse_reader(Cursor::new(bytes.to_vec()))?;
    let sheet = &document.sheets[0];
    let expected: [(f64, u32); 4] = [
        (0.0, 0xfff8696b),
        (1.0 / 3.0, 0xffc68570),
        (2.0 / 3.0, 0xff95a276),
        (1.0, 0xff63be7b),
    ];
    for (row, (fraction, fill)) in expected.iter().enumerate() {
        let cell = sheet
            .cells
            .iter()
            .find(|cell| cell.row == row as u32 && cell.column == 0)
            .ok_or("missing A cell")?;
        let cf = cell.cf.as_ref().ok_or("missing cf result")?;
        assert_eq!(cf.fill, Some(*fill), "A{} fill", row + 1);
        let bar = cf.data_bar.ok_or("missing data bar")?;
        assert!(
            (f64::from(bar.fraction) - fraction).abs() < 1e-6,
            "A{} fraction {} vs {fraction}",
            row + 1,
            bar.fraction
        );
        assert_eq!(bar.axis, 0.0);
        assert!(!bar.negative);
        assert_eq!(bar.color, 0xff638ec6);
        assert!(bar.show_value);
    }
    // 公式格 A6 在 sqref 之外：保留缓存值 999、无 cf 结果
    let a6 = sheet
        .cells
        .iter()
        .find(|cell| cell.row == 5 && cell.column == 0)
        .ok_or("missing A6")?;
    assert_eq!(a6.value, Some(999.0));
    assert!(a6.cf.is_none());
    // 条件格式已解析，不再出现在未支持告警里
    assert!(
        !document
            .warnings
            .iter()
            .any(|warning| warning.contains("conditional formatting")),
        "warnings: {:?}",
        document.warnings
    );
    Ok(())
}

fn document_with_cf_sheet(cf: &str) -> TestResult<Document> {
    let mut parts = xlsx::parts();
    let body = format!(
        r#"<sheetData><row r="1"><c r="A1"><v>10</v></c></row><row r="2"><c r="A2"><v>20</v></c></row></sheetData>{cf}"#
    );
    replace(&mut parts, "xl/worksheets/sheet2.xml", &xlsx::sheet(&body));
    replace(
        &mut parts,
        "xl/worksheets/sheet1.xml",
        &xlsx::sheet("<sheetData/>"),
    );
    Ok(parse_reader(Cursor::new(archive(&parts)?))?)
}

fn fill_of(document: &Document, row: u32) -> Option<u32> {
    document.sheets[0]
        .cells
        .iter()
        .find(|cell| cell.row == row && cell.column == 0)
        .and_then(|cell| cell.cf.as_ref())
        .and_then(|cf| cf.fill)
}

const SCALE_RED_GREEN: &str = r#"<colorScale><cfvo type="min"/><cfvo type="max"/><color rgb="FFF8696B"/><color rgb="FF63BE7B"/></colorScale>"#;
const SCALE_BLUE_YELLOW: &str = r#"<colorScale><cfvo type="min"/><cfvo type="max"/><color rgb="FF0000FF"/><color rgb="FFFFFF00"/></colorScale>"#;

/// A3 对账：stopIfTrue 在命中后截断后续规则——第二条色阶不得覆盖第一条的结果
#[test]
fn stop_if_true_truncates_lower_priority_rules() -> TestResult {
    let cf = format!(
        r#"<conditionalFormatting sqref="A1:A2"><cfRule type="colorScale" priority="1" stopIfTrue="1">{SCALE_RED_GREEN}</cfRule></conditionalFormatting><conditionalFormatting sqref="A1:A2"><cfRule type="colorScale" priority="2">{SCALE_BLUE_YELLOW}</cfRule></conditionalFormatting>"#
    );
    let document = document_with_cf_sheet(&cf)?;
    assert_eq!(fill_of(&document, 0), Some(0xfff8696b));
    assert_eq!(fill_of(&document, 1), Some(0xff63be7b));
    Ok(())
}

/// A3 对账：多规则按 priority 升序套用、同类结果后写覆盖先写——与文档序无关，
/// priority 较大（较后套用）的蓝黄渐变最终生效，尽管它在文档中排第一
#[test]
fn priority_order_overrides_document_order() -> TestResult {
    let cf = format!(
        r#"<conditionalFormatting sqref="A1:A2"><cfRule type="colorScale" priority="2">{SCALE_BLUE_YELLOW}</cfRule></conditionalFormatting><conditionalFormatting sqref="A1:A2"><cfRule type="colorScale" priority="1">{SCALE_RED_GREEN}</cfRule></conditionalFormatting>"#
    );
    let document = document_with_cf_sheet(&cf)?;
    assert_eq!(fill_of(&document, 0), Some(0xff0000ff));
    assert_eq!(fill_of(&document, 1), Some(0xffffff00));
    Ok(())
}
