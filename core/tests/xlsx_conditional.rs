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
