use super::{format, rich_text, unsigned, Workbook};
use crate::model::{Cell, Document};
use crate::xml::Node;
use crate::{Error, Result};

impl Workbook {
    pub(super) fn style_index(&self, value: &str, fallback: u32) -> Result<u32> {
        let index = if value.is_empty() {
            fallback
        } else {
            unsigned(value)?
        };
        if usize::try_from(index)
            .ok()
            .is_none_or(|index| index >= self.styles.len())
        {
            return Err(Error::Invalid("Invalid XLSX cell style reference"));
        }
        Ok(index)
    }

    pub(super) fn cell(
        &mut self,
        node: &Node,
        mut cell: Cell,
        document: &mut Document,
    ) -> Result<Cell> {
        self.budget.cell()?;
        cell.style = self.style_index(node.attr("s"), cell.style)?;
        let formula = node.child("f");
        let value = node.child("v");
        if let Some(formula) = formula {
            if value.is_none_or(|value| value.text.is_empty() && node.attr("t") != "str") {
                cell.text = if formula.text.is_empty() {
                    "[Formula result unavailable]".to_owned()
                } else {
                    format!("={}", formula.text)
                };
                document.warn("Formula without a cached result is shown without evaluation");
                // 先截断后计数：预算按模型实际保留量扣费，与 CSV 口径一致。
                truncate_preview(&mut cell.text, document);
                self.budget.text(&cell.text)?;
                return Ok(cell);
            }
        }
        let raw = value.map_or("", |value| value.text.as_str());
        match node.attr("t") {
            "inlineStr" => {
                cell.text = node.child("is").map(rich_text).unwrap_or_default();
            }
            "s" => {
                let index = usize::try_from(unsigned(raw)?)
                    .map_err(|_| Error::Invalid("Invalid shared string index"))?;
                cell.text = self
                    .strings
                    .get(index)
                    .ok_or(Error::Invalid("Invalid shared string index"))?
                    .clone();
            }
            "b" => {
                // 布尔格内部值统一为 1/0，供条件格式统计口径与数值格一致
                cell.value = match raw {
                    "1" => Some(1.0),
                    "0" => Some(0.0),
                    _ => return Err(Error::Invalid("Invalid XLSX boolean cell")),
                };
                cell.text = if raw == "1" { "TRUE" } else { "FALSE" }.to_owned();
            }
            "str" | "e" => {
                // 公式字符串缓存若本身是数字文本则保留为内部值；错误格解析失败自然为 None
                cell.value = raw.parse::<f64>().ok().filter(|v| v.is_finite());
                cell.text = raw.to_owned();
            }
            "d" => {
                // ISO 8601 日期单元格：先换算为工作表基准日序列号，再按单元格样式渲染。
                // 未指定格式时按是否含时间选择默认模板，使其与序列号日期一致地右对齐。
                if let Some((serial, has_time)) = super::dates::iso_to_serial(raw, self.date1904) {
                    // 日期格内部值统一为工作表基准日序列号（serial 为序列号的文本形式）
                    cell.value = serial.parse::<f64>().ok().filter(|v: &f64| v.is_finite());
                    let index = usize::try_from(cell.style)
                        .map_err(|_| Error::Invalid("Invalid style index"))?;
                    let code = self.styles[index].format.as_deref();
                    let effective = match code {
                        None | Some("General" | "general" | "@") => Some(if has_time {
                            "yyyy-mm-dd hh:mm:ss"
                        } else {
                            "yyyy-mm-dd"
                        }),
                        Some(other) => Some(other),
                    };
                    match effective.and_then(|code| format::display(&serial, code, self.date1904)) {
                        Some(text) => {
                            cell.text = text;
                            cell.numeric = true;
                        }
                        None => {
                            document.warn(
                                "Unsupported number format or precision; raw numeric value retained",
                            );
                            cell.text = raw.to_owned();
                        }
                    }
                } else {
                    cell.text = raw.to_owned();
                    document.warn("Invalid ISO date cell; raw value retained");
                }
            }
            "" | "n" => {
                if !raw.is_empty() {
                    let parsed = raw.parse::<f64>().ok().filter(|v: &f64| v.is_finite());
                    if parsed.is_none() {
                        return Err(Error::Invalid("Invalid XLSX numeric cell"));
                    }
                    // 数值格保留 <v> 原值、公式格保留缓存值，供解析期条件格式求值（不重算公式）
                    cell.value = parsed;
                    cell.numeric = true;
                    let index = usize::try_from(cell.style)
                        .map_err(|_| Error::Invalid("Invalid style index"))?;
                    let code = self.styles[index].format.as_deref();
                    cell.text = match code
                        .and_then(|code| format::display(raw, code, self.date1904))
                    {
                        Some(text) => text,
                        None => {
                            document.warn("Unsupported number format or precision; raw numeric value retained");
                            raw.to_owned()
                        }
                    };
                }
            }
            _ => return Err(Error::Invalid("Unsupported XLSX cell type")),
        }
        truncate_preview(&mut cell.text, document);
        self.budget.text(&cell.text)?;
        Ok(cell)
    }
}

const MAX_CELL_PREVIEW_UTF16: usize = 4096;

fn truncate_preview(text: &mut String, document: &mut Document) {
    if text.len() <= MAX_CELL_PREVIEW_UTF16 {
        return;
    }
    let mut units = 0_usize;
    let mut split_at = None;
    let mut last_boundary = 0_usize;
    for (idx, ch) in text.char_indices() {
        let len = ch.len_utf16();
        if units + len < MAX_CELL_PREVIEW_UTF16 {
            last_boundary = idx + ch.len_utf8();
        }
        units += len;
        if units > MAX_CELL_PREVIEW_UTF16 {
            split_at = Some(last_boundary);
            break;
        }
    }
    if let Some(end) = split_at {
        text.truncate(end);
        text.push('\u{2026}');
        document.warn("Long spreadsheet cell text is truncated in the preview");
    }
}
