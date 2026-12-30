// Portions adapted from oxpage (crates/xlsx/src/model.rs, crates/xlsx/src/parser.rs,
// crates/xlsx/src/style.rs), Copyright (c) 2026 oxpage contributors,
// licensed under MIT OR Apache-2.0; used under the Apache License, Version 2.0.
//! XLSX 条件格式：规则模型与解析（求值在同文件后半部分）。
//!
//! 规则只活在 xlsx 模块内部，不进跨语言模型：原始数值只在解析期存在，
//! 求值必须在 core 内完成，宿主只拿到每格的求值结果（`Cell.cf`）。
//! 规则模型结构参照 oxpage 的 `ConditionalFormatting` / `CfRule` / `CfRuleType`，
//! 解析按本仓库的 `xml::Node` 树 API 重写。

use super::colors::Colors;
use super::{boolean, coordinates, unsigned};
use crate::limits::ParseLimits;
use crate::model::{Cell, CellRange, DataBar, Document};
use crate::xml::Node;
use crate::{Error, Result};

/// 一组 `<conditionalFormatting>`：一个 sqref（可多区域）下的一组规则
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(super) struct ConditionalFormatting {
    pub sqref: Vec<CellRange>,
    pub rules: Vec<CfRule>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(super) struct CfRule {
    pub rule_type: CfRuleType,
    /// 套用顺序：全部覆盖规则按 priority 升序依次套用（同值时按文档序）
    pub priority: i32,
    pub stop_if_true: bool,
    /// 指向 styles.xml `<dxfs>` 的下标（dxf 套用批次接入求值）
    pub dxf_id: Option<usize>,
}

/// cfvo（条件格式数值点）：kind 为 min|max|num|percent|percentile|formula 等原始字符串
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(super) struct CfvoSpec {
    pub kind: String,
    pub val: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(super) enum CfRuleType {
    CellIs {
        operator: String,
        formulas: Vec<String>,
    },
    DuplicateValues,
    UniqueValues,
    Top10 {
        rank: u32,
        percent: bool,
        bottom: bool,
    },
    AboveAverage {
        above: bool,
        equal_average: bool,
        std_dev: Option<i32>,
    },
    DataBar {
        /// 条色（ARGB），缺省时求值期回退默认蓝
        color: Option<u32>,
        points: Vec<CfvoSpec>,
        show_value: bool,
    },
    ColorScale {
        points: Vec<CfvoSpec>,
        /// 与 points 对应的插值色（ARGB）
        colors: Vec<u32>,
    },
    IconSet {
        icon_set: String,
        show_value: bool,
        reverse: bool,
        points: Vec<CfvoSpec>,
    },
    Expression {
        formula: String,
    },
    ContainsText {
        operator: String,
        text: String,
    },
    ContainsBlanks,
    NotContainsBlanks,
}

/// 解析 worksheet 根节点下全部 `<conditionalFormatting>` 组。
pub(super) fn parse(
    root: &Node,
    colors: &Colors,
    limits: ParseLimits,
    document: &mut Document,
) -> Result<Vec<ConditionalFormatting>> {
    let mut groups = Vec::new();
    for node in root.named("conditionalFormatting") {
        let mut sqref = Vec::new();
        for token in node.attr("sqref").split_whitespace() {
            sqref.push(sqref_range(token, limits)?);
        }
        let mut rules = Vec::new();
        for rule_node in node.named("cfRule") {
            rules.push(rule(rule_node, colors, document)?);
        }
        groups.push(ConditionalFormatting { sqref, rules });
    }
    Ok(groups)
}

/// sqref 的单个区域：允许 `$A$1:$A$4` 的绝对引用写法与单格 `A1` 写法
fn sqref_range(token: &str, limits: ParseLimits) -> Result<CellRange> {
    let cleaned: String = token.chars().filter(|ch| *ch != '$').collect();
    if cleaned.contains(':') {
        coordinates::range(&cleaned, limits)
    } else {
        let (row, column) = coordinates::coordinate(&cleaned, limits)?;
        Ok(CellRange {
            start_row: row,
            start_column: column,
            end_row: row,
            end_column: column,
        })
    }
}

fn rule(node: &Node, colors: &Colors, document: &mut Document) -> Result<CfRule> {
    let priority = node.attr("priority").parse::<i32>().unwrap_or(1);
    let stop_if_true = boolean(node.attr("stopIfTrue"), false)?;
    let dxf_id = if node.attr("dxfId").is_empty() {
        None
    } else {
        Some(
            usize::try_from(unsigned(node.attr("dxfId"))?)
                .map_err(|_| Error::Invalid("Invalid XLSX conditional format dxf reference"))?,
        )
    };
    let formulas: Vec<String> = node.named("formula").map(|f| f.text.clone()).collect();
    let rule_type = match node.attr("type") {
        "cellIs" => CfRuleType::CellIs {
            operator: node.attr("operator").to_owned(),
            formulas,
        },
        "duplicateValues" => CfRuleType::DuplicateValues,
        "uniqueValues" => CfRuleType::UniqueValues,
        "top10" => CfRuleType::Top10 {
            rank: if node.attr("rank").is_empty() {
                10
            } else {
                unsigned(node.attr("rank"))?
            },
            percent: boolean(node.attr("percent"), false)?,
            bottom: boolean(node.attr("bottom"), false)?,
        },
        "aboveAverage" => CfRuleType::AboveAverage {
            above: boolean(node.attr("aboveAverage"), true)?,
            equal_average: boolean(node.attr("equalAverage"), false)?,
            std_dev: node.attr("stdDev").parse::<i32>().ok(),
        },
        "dataBar" => {
            let bar = node.child("dataBar");
            CfRuleType::DataBar {
                color: match bar.and_then(|bar| bar.child("color")) {
                    Some(color) => Some(colors.color(Some(color), 0, document)?),
                    None => None,
                },
                points: bar.map(cfvos).unwrap_or_default(),
                show_value: match bar {
                    Some(bar) => boolean(bar.attr("showValue"), true)?,
                    None => true,
                },
            }
        }
        "colorScale" => {
            let scale = node.child("colorScale");
            let mut scale_colors = Vec::new();
            if let Some(scale) = scale {
                for color in scale.named("color") {
                    scale_colors.push(colors.color(Some(color), 0xffffffff, document)?);
                }
            }
            CfRuleType::ColorScale {
                points: scale.map(cfvos).unwrap_or_default(),
                colors: scale_colors,
            }
        }
        "iconSet" => {
            let set = node.child("iconSet");
            CfRuleType::IconSet {
                icon_set: match set {
                    Some(set) if !set.attr("iconSet").is_empty() => set.attr("iconSet").to_owned(),
                    _ => "3TrafficLights1".to_owned(),
                },
                show_value: match set {
                    Some(set) => boolean(set.attr("showValue"), true)?,
                    None => true,
                },
                reverse: match set {
                    Some(set) => boolean(set.attr("reverse"), false)?,
                    None => false,
                },
                points: set.map(cfvos).unwrap_or_default(),
            }
        }
        "containsText" => CfRuleType::ContainsText {
            operator: node.attr("operator").to_owned(),
            text: node.attr("text").to_owned(),
        },
        "containsBlanks" => CfRuleType::ContainsBlanks,
        "notContainsBlanks" => CfRuleType::NotContainsBlanks,
        // expression 与未知 type 一律按 Expression 兜底（与 oxpage 解析口径一致）：
        // 本批不求值这类规则，后续批次按「跳过 + warning」处理，不静默误算。
        _ => CfRuleType::Expression {
            formula: formulas.into_iter().next().unwrap_or_default(),
        },
    };
    Ok(CfRule {
        rule_type,
        priority,
        stop_if_true,
        dxf_id,
    })
}

fn cfvos(parent: &Node) -> Vec<CfvoSpec> {
    parent
        .named("cfvo")
        .map(|node| CfvoSpec {
            kind: node.attr("type").to_owned(),
            val: if node.attr("val").is_empty() {
                None
            } else {
                Some(node.attr("val").to_owned())
            },
        })
        .collect()
}

/// 求值后处理：worksheet 解析收尾、全部单元格就位后调用，结果写进 `Cell.cf`。
///
/// 套用口径（对照 oxpage `apply_conditional_formatting` 的可观察行为定版，后续批次改动以此为准）：
/// - 全部覆盖该格的规则按 priority 升序依次套用，同 priority 时按组序、组内序；
/// - 每类结果独立覆盖：fill 后写覆盖先写，dataBar 只保留最后命中的一条（icon 同理）；
///   dataBar 与 colorScale 互不覆盖、可同时命中并存（验收夹具正是此情形）；
/// - `stop_if_true` 只在规则实际命中（产出了可视结果，或后续批次中套用了 dxf）后截断后续规则，
///   未命中的规则不触发截断；
/// - 本批只求值 dataBar / colorScale 两类；其余类型已解析保留、后续批次接入求值，
///   接入前不产出结果、也不触发截断。
///
/// 与 oxpage 的实现差异：oxpage 在绘制期逐格调用求值、每条规则每格都重扫一遍区域；
/// 这里在解析期先按规则预计算区域统计（排序后的数值数组），再逐格套用。
pub(super) fn apply(groups: &[ConditionalFormatting], cells: &mut [Cell]) {
    if groups.is_empty() {
        return;
    }
    // 区域统计预计算：每条 dataBar/colorScale 规则只扫一遍自己的 sqref
    let mut stats: Vec<Vec<Option<Vec<f64>>>> = Vec::with_capacity(groups.len());
    for group in groups {
        let mut per_rule = Vec::with_capacity(group.rules.len());
        for rule in &group.rules {
            let numbers = if matches!(
                rule.rule_type,
                CfRuleType::DataBar { .. } | CfRuleType::ColorScale { .. }
            ) {
                let mut numbers: Vec<f64> = cells
                    .iter()
                    .filter(|cell| {
                        group
                            .sqref
                            .iter()
                            .any(|range| contains(range, cell.row, cell.column))
                    })
                    .filter_map(|cell| cell.value)
                    .collect();
                numbers.sort_by(f64::total_cmp);
                Some(numbers)
            } else {
                None
            };
            per_rule.push(numbers);
        }
        stats.push(per_rule);
    }

    for index in 0..cells.len() {
        let (row, column, value) = (cells[index].row, cells[index].column, cells[index].value);
        let mut applicable: Vec<(i32, usize, usize)> = Vec::new();
        for (group_index, group) in groups.iter().enumerate() {
            if group.sqref.iter().any(|range| contains(range, row, column)) {
                for (rule_index, rule) in group.rules.iter().enumerate() {
                    applicable.push((rule.priority, group_index, rule_index));
                }
            }
        }
        applicable.sort_by_key(|&(priority, group_index, rule_index)| {
            (priority, group_index, rule_index)
        });
        for (_, group_index, rule_index) in applicable {
            let rule = &groups[group_index].rules[rule_index];
            let numbers = stats[group_index][rule_index].as_deref().unwrap_or(&[]);
            let matched = match &rule.rule_type {
                CfRuleType::DataBar {
                    color,
                    points,
                    show_value,
                } => match value {
                    Some(value) => {
                        let (fraction, axis, negative) = data_bar(points, numbers, value);
                        cells[index].cf.get_or_insert_default().data_bar = Some(DataBar {
                            fraction: fraction as f32,
                            axis: axis as f32,
                            negative,
                            color: color.unwrap_or(0xff638ec6),
                            show_value: *show_value,
                        });
                        true
                    }
                    None => false,
                },
                CfRuleType::ColorScale { points, colors } => match value {
                    Some(value) => match color_scale(points, colors, numbers, value) {
                        Some(fill) => {
                            cells[index].cf.get_or_insert_default().fill = Some(fill);
                            true
                        }
                        None => false,
                    },
                    None => false,
                },
                _ => false,
            };
            if matched && rule.stop_if_true {
                break;
            }
        }
    }
}

fn contains(range: &CellRange, row: u32, column: u32) -> bool {
    row >= range.start_row
        && row <= range.end_row
        && column >= range.start_column
        && column <= range.end_column
}

/// cfvo 求值：按 kind 在区域数值集合上取值（移植 oxpage `resolve_cfvo` 的纯计算逻辑）。
/// `is_max_default` 区分该点位是「上限位」还是「下限位」，只影响 num 无 val 与未知 kind 的回退。
fn resolve_cfvo(spec: &CfvoSpec, sorted_nums: &[f64], is_max_default: bool) -> f64 {
    if sorted_nums.is_empty() {
        return spec
            .val
            .as_deref()
            .and_then(|text| text.parse::<f64>().ok())
            .unwrap_or(0.0);
    }
    let min_v = sorted_nums[0];
    let max_v = sorted_nums[sorted_nums.len() - 1];
    match spec.kind.as_str() {
        "min" => min_v,
        "max" => max_v,
        "num" => spec
            .val
            .as_deref()
            .and_then(|text| text.parse::<f64>().ok())
            .unwrap_or(if is_max_default { max_v } else { min_v }),
        "percent" => {
            let p = spec
                .val
                .as_deref()
                .and_then(|text| text.parse::<f64>().ok())
                .unwrap_or(50.0)
                .clamp(0.0, 100.0)
                / 100.0;
            min_v + (max_v - min_v) * p
        }
        "percentile" => {
            let p = spec
                .val
                .as_deref()
                .and_then(|text| text.parse::<f64>().ok())
                .unwrap_or(50.0)
                .clamp(0.0, 100.0)
                / 100.0;
            let index = ((sorted_nums.len() - 1) as f64 * p).round() as usize;
            sorted_nums[index.min(sorted_nums.len() - 1)]
        }
        _ => {
            if is_max_default {
                max_v
            } else {
                min_v
            }
        }
    }
}

/// 数据条几何：返回（条宽比例，零轴位置，是否负向）。
/// 移植 oxpage 的纯计算逻辑：同号时条宽为 (v-min)/(max-min)；跨零时按零轴分段，
/// 负值条宽以零轴为界钳位；上下限相等时条宽为满格。
fn data_bar(points: &[CfvoSpec], numbers: &[f64], value: f64) -> (f64, f64, bool) {
    let min_v = points
        .first()
        .map(|point| resolve_cfvo(point, numbers, false))
        .unwrap_or_else(|| numbers.first().copied().unwrap_or(0.0));
    let max_v = points
        .get(1)
        .map(|point| resolve_cfvo(point, numbers, true))
        .unwrap_or_else(|| numbers.last().copied().unwrap_or(1.0));
    let span = max_v - min_v;
    if span.abs() <= 1e-12 {
        (1.0, 0.0, false)
    } else if min_v < 0.0 && max_v > 0.0 {
        let axis = (-min_v / span).clamp(0.0, 1.0);
        if value < 0.0 {
            (((-value) / span).clamp(0.0, axis), axis, true)
        } else {
            ((value / span).clamp(0.0, 1.0 - axis), axis, false)
        }
    } else {
        (((value - min_v) / span).clamp(0.0, 1.0), 0.0, false)
    }
}

/// 色阶插值：两色时单段线性插值，三色时以中点分两段（移植 oxpage 的分段口径）。
fn color_scale(points: &[CfvoSpec], colors: &[u32], numbers: &[f64], value: f64) -> Option<u32> {
    if colors.len() >= 3 && points.len() >= 3 {
        let p0 = resolve_cfvo(&points[0], numbers, false);
        let p1 = resolve_cfvo(&points[1], numbers, false);
        let p2 = resolve_cfvo(&points[2], numbers, true);
        if value <= p1 {
            let t = if (p1 - p0).abs() <= 1e-12 {
                0.0
            } else {
                (value - p0) / (p1 - p0)
            };
            Some(lerp_argb(colors[0], colors[1], t))
        } else {
            let t = if (p2 - p1).abs() <= 1e-12 {
                1.0
            } else {
                (value - p1) / (p2 - p1)
            };
            Some(lerp_argb(colors[1], colors[2], t))
        }
    } else if colors.len() >= 2 && points.len() >= 2 {
        let p0 = resolve_cfvo(&points[0], numbers, false);
        let p1 = resolve_cfvo(&points[1], numbers, true);
        let t = if (p1 - p0).abs() <= 1e-12 {
            0.5
        } else {
            (value - p0) / (p1 - p0)
        };
        Some(lerp_argb(colors[0], colors[1], t))
    } else {
        None
    }
}

/// ARGB 逐通道线性插值，通道值按四舍五入取整（移植 oxpage `lerp_rgba` 口径）
fn lerp_argb(a: u32, b: u32, t: f64) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |shift: u32| -> u32 {
        let x = f64::from((a >> shift) & 0xff);
        let y = f64::from((b >> shift) & 0xff);
        (x * (1.0 - t) + y * t).round().clamp(0.0, 255.0) as u32
    };
    (mix(24) << 24) | (mix(16) << 16) | (mix(8) << 8) | mix(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_sheet(xml: &str) -> Result<Vec<ConditionalFormatting>> {
        let root = crate::xml::parse(xml.as_bytes().to_vec())?;
        let colors = Colors::new(None, None)?;
        let mut document = Document::new(crate::model::Kind::XLSX);
        parse(&root, &colors, ParseLimits::default(), &mut document)
    }

    /// 与验收夹具 cf-formula.xlsx 的 sheet1 规则段同构：dataBar + 两色 colorScale
    #[test]
    fn parses_databar_and_colorscale_rules() -> Result<()> {
        let groups = parse_sheet(
            r#"<worksheet><conditionalFormatting sqref="A1:A4"><cfRule type="dataBar" priority="1"><dataBar><cfvo type="min"/><cfvo type="max"/><color rgb="FF638EC6"/></dataBar></cfRule></conditionalFormatting><conditionalFormatting sqref="A1:A4"><cfRule type="colorScale" priority="2"><colorScale><cfvo type="min"/><cfvo type="max"/><color rgb="FFF8696B"/><color rgb="FF63BE7B"/></colorScale></cfRule></conditionalFormatting></worksheet>"#,
        )?;
        assert_eq!(groups.len(), 2);
        let range = groups[0].sqref[0];
        assert_eq!(
            (
                range.start_row,
                range.start_column,
                range.end_row,
                range.end_column
            ),
            (0, 0, 3, 0)
        );
        assert_eq!(groups[0].rules.len(), 1);
        let first = &groups[0].rules[0];
        assert_eq!(first.priority, 1);
        assert!(!first.stop_if_true);
        assert_eq!(first.dxf_id, None);
        match &first.rule_type {
            CfRuleType::DataBar {
                color,
                points,
                show_value,
            } => {
                assert_eq!(*color, Some(0xff638ec6));
                assert!(*show_value);
                assert_eq!(points.len(), 2);
                assert_eq!(points[0].kind, "min");
                assert_eq!(points[0].val, None);
                assert_eq!(points[1].kind, "max");
            }
            other => panic!("expected dataBar, got {other:?}"),
        }
        let second = &groups[1].rules[0];
        assert_eq!(second.priority, 2);
        match &second.rule_type {
            CfRuleType::ColorScale { points, colors } => {
                assert_eq!(points.len(), 2);
                assert_eq!(colors, &vec![0xfff8696b, 0xff63be7b]);
            }
            other => panic!("expected colorScale, got {other:?}"),
        }
        Ok(())
    }

    /// 其余 cfRule type 的解析：属性与子元素逐项落模型，未知 type 按 Expression 兜底
    #[test]
    fn parses_remaining_rule_types() -> Result<()> {
        let groups = parse_sheet(
            r#"<worksheet><conditionalFormatting sqref="A1:B2 C3"><cfRule type="cellIs" operator="between" priority="3" dxfId="1" stopIfTrue="1"><formula>1</formula><formula>5</formula></cfRule><cfRule type="top10" rank="5" percent="1" bottom="1" priority="4"/><cfRule type="aboveAverage" aboveAverage="0" equalAverage="1" stdDev="2" priority="5"/><cfRule type="duplicateValues" priority="6"/><cfRule type="uniqueValues" priority="7"/><cfRule type="containsText" operator="containsText" text="foo" priority="8"><formula>NOT(ISERROR(SEARCH("foo",A1)))</formula></cfRule><cfRule type="containsBlanks" priority="9"/><cfRule type="notContainsBlanks" priority="10"/><cfRule type="iconSet" priority="11"><iconSet iconSet="3Arrows" reverse="1" showValue="0"><cfvo type="percent" val="0"/><cfvo type="percent" val="33"/><cfvo type="percent" val="67"/></iconSet></cfRule><cfRule type="expression" priority="12"><formula>$A1&gt;1</formula></cfRule><cfRule type="timePeriod" priority="13"><formula>TODAY()</formula></cfRule></conditionalFormatting></worksheet>"#,
        )?;
        assert_eq!(groups.len(), 1);
        // sqref 多区域：A1:B2 与单格 C3
        assert_eq!(groups[0].sqref.len(), 2);
        let single = groups[0].sqref[1];
        assert_eq!(
            (
                single.start_row,
                single.start_column,
                single.end_row,
                single.end_column
            ),
            (2, 2, 2, 2)
        );
        let rules = &groups[0].rules;
        assert_eq!(rules.len(), 11);
        match &rules[0].rule_type {
            CfRuleType::CellIs { operator, formulas } => {
                assert_eq!(operator, "between");
                assert_eq!(formulas, &vec!["1".to_owned(), "5".to_owned()]);
            }
            other => panic!("expected cellIs, got {other:?}"),
        }
        assert_eq!(rules[0].dxf_id, Some(1));
        assert!(rules[0].stop_if_true);
        match &rules[1].rule_type {
            CfRuleType::Top10 {
                rank,
                percent,
                bottom,
            } => assert_eq!((*rank, *percent, *bottom), (5, true, true)),
            other => panic!("expected top10, got {other:?}"),
        }
        match &rules[2].rule_type {
            CfRuleType::AboveAverage {
                above,
                equal_average,
                std_dev,
            } => assert_eq!((*above, *equal_average, *std_dev), (false, true, Some(2))),
            other => panic!("expected aboveAverage, got {other:?}"),
        }
        assert!(matches!(rules[3].rule_type, CfRuleType::DuplicateValues));
        assert!(matches!(rules[4].rule_type, CfRuleType::UniqueValues));
        match &rules[5].rule_type {
            CfRuleType::ContainsText { operator, text } => {
                assert_eq!(operator, "containsText");
                assert_eq!(text, "foo");
            }
            other => panic!("expected containsText, got {other:?}"),
        }
        assert!(matches!(rules[6].rule_type, CfRuleType::ContainsBlanks));
        assert!(matches!(rules[7].rule_type, CfRuleType::NotContainsBlanks));
        match &rules[8].rule_type {
            CfRuleType::IconSet {
                icon_set,
                show_value,
                reverse,
                points,
            } => {
                assert_eq!(icon_set, "3Arrows");
                assert!(!show_value);
                assert!(reverse);
                assert_eq!(points.len(), 3);
                assert_eq!(points[1].kind, "percent");
                assert_eq!(points[1].val.as_deref(), Some("33"));
            }
            other => panic!("expected iconSet, got {other:?}"),
        }
        match &rules[9].rule_type {
            CfRuleType::Expression { formula } => assert_eq!(formula, "$A1>1"),
            other => panic!("expected expression, got {other:?}"),
        }
        // timePeriod 在 oxpage 同样落 Expression 兜底
        assert!(matches!(rules[10].rule_type, CfRuleType::Expression { .. }));
        Ok(())
    }

    /// cfvo 五种 kind 的求值口径逐项对账（集合 10/20/30/40）
    #[test]
    fn resolves_all_cfvo_kinds() {
        let nums = [10.0, 20.0, 30.0, 40.0];
        let spec = |kind: &str, val: Option<&str>| CfvoSpec {
            kind: kind.to_owned(),
            val: val.map(str::to_owned),
        };
        assert_eq!(resolve_cfvo(&spec("min", None), &nums, false), 10.0);
        assert_eq!(resolve_cfvo(&spec("max", None), &nums, true), 40.0);
        assert_eq!(resolve_cfvo(&spec("num", Some("25")), &nums, false), 25.0);
        assert_eq!(resolve_cfvo(&spec("num", None), &nums, false), 10.0);
        assert_eq!(resolve_cfvo(&spec("num", None), &nums, true), 40.0);
        assert_eq!(
            resolve_cfvo(&spec("percent", Some("50")), &nums, false),
            25.0
        );
        // percentile 按 (n-1)*p 四舍五入取下标：p=50 -> 下标 2 -> 30
        assert_eq!(
            resolve_cfvo(&spec("percentile", Some("50")), &nums, false),
            30.0
        );
        // 未知 kind（含 formula）按上下限位回退
        assert_eq!(
            resolve_cfvo(&spec("formula", Some("1")), &nums, false),
            10.0
        );
        assert_eq!(resolve_cfvo(&spec("formula", Some("1")), &nums, true), 40.0);
        // 空集合只认 num 字面量
        assert_eq!(resolve_cfvo(&spec("num", Some("7")), &[], false), 7.0);
        assert_eq!(resolve_cfvo(&spec("min", None), &[], false), 0.0);
    }
}
