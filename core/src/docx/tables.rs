use super::cell_style::TableStyler;
use super::{alternate, format, skipped, Parser, MAX_CELLS};
use crate::limits::{LimitError, LimitKind, ParseLimits};
use crate::model::{is_east_asian_char, CellRange, Element, ElementType, Paragraph};
use crate::xml::{self, Node};
use crate::{Error, Result};
use std::collections::HashMap;

/// 平台层统一默认单元格内边距 `[top, right, bottom, left]`（point）。
const DEFAULT_CELL_PADDING: [f32; 4] = [5.0, 5.0, 5.0, 5.0];

impl Parser<'_> {
    pub(super) fn table(&mut self, node: &Node) -> Result<Element> {
        let limits = self.package.limits();
        let mut table = Element {
            kind: ElementType::TABLE,
            stroke: 0xffdadce0,
            ..Element::default()
        };
        // 表格样式结算器：随解析循环累积声明，行补齐后一次性生成三个样式矩阵
        let mut styler = TableStyler::new(node, &self.styles);
        let tbl_pr = node.child("tblPr");
        let is_fixed_layout = tbl_pr
            .and_then(|n| n.child("tblLayout"))
            .is_some_and(|n| n.attr("type").eq_ignore_ascii_case("fixed"));
        let mut tbl_cell_mar = DEFAULT_CELL_PADDING;
        let mut any_margin_declared = false;
        if let Some(mar) = tbl_pr.and_then(|n| n.child("tblCellMar")) {
            any_margin_declared |= apply_cell_margins(&mut tbl_cell_mar, mar);
        }
        if let Some(borders) = tbl_pr.and_then(|n| n.child("tblBorders")) {
            for border_name in ["top", "left", "bottom", "right", "insideH", "insideV"] {
                if let Some(border) = borders.child(border_name) {
                    let val = border.attr("val");
                    if val == "none" || val == "nil" {
                        continue;
                    }
                    let color = border.attr("color");
                    if !color.is_empty() && color != "auto" {
                        if let Ok(c) = u32::from_str_radix(color, 16) {
                            table.stroke = 0xff000000 | c;
                        }
                    } else if color == "auto" || !val.is_empty() {
                        table.stroke = 0xff000000;
                    }
                    let sz = border.attr("sz");
                    if !sz.is_empty() {
                        if let Ok(s) = sz.parse::<f32>() {
                            table.stroke_width = (s / 8.0).max(0.5);
                        }
                    }
                    if table.stroke != 0xffdadce0 {
                        break;
                    }
                }
            }
        }
        if let Some(grid) = node.child("tblGrid") {
            for column in grid.named("gridCol") {
                columns(table.column_widths.len() + 1, limits)?;
                table
                    .column_widths
                    .push(format::points(column.attr("w"), 0.0));
            }
        }
        let mut column_pcts: Vec<f32> = vec![0.0; table.column_widths.len()];
        let mut row_heights: Vec<f32> = Vec::new();
        let mut cell_paddings: Vec<Vec<[f32; 4]>> = Vec::new();
        let mut active_v_merges: HashMap<usize, (u32, u32, u32)> = HashMap::new();
        for (r_idx, row) in node.named("tr").enumerate() {
            let row_num = r_idx as u32;
            if table.rows.len() >= limits.max_table_rows as usize {
                return Err(LimitError::new(
                    LimitKind::TableRows,
                    u64::from(limits.max_table_rows),
                    table.rows.len() as u64 + 1,
                )
                .into());
            }
            let properties = row.child("trPr");
            let before = grid_count(properties, "gridBefore", 0, limits)?;
            let after = grid_count(properties, "gridAfter", 0, limits)?;
            let row_height = properties
                .and_then(|p| p.child("trHeight"))
                .map_or(0.0, |h| {
                    if h.attr("hRule").eq_ignore_ascii_case("nil") {
                        0.0
                    } else {
                        format::points(h.attr("val"), 0.0)
                    }
                });
            row_heights.push(row_height);
            // 行级 trPr/tblPrEx 的底纹与边框覆盖
            styler.row(row_num, properties, &self.styles);
            let mut cells = Vec::new();
            let mut row_paddings = Vec::new();
            self.pad(&mut cells, before)?;
            row_paddings.resize(before, tbl_cell_mar);
            let mut continued_in_row = Vec::new();
            for cell in row.named("tc") {
                let properties = cell.child("tcPr");
                let span = grid_count(properties, "gridSpan", 1, limits)?;
                let start_col = cells.len() as u32;
                let end = cells.len() + span;
                let end_col = (end.saturating_sub(1)) as u32;
                columns(end, limits)?;
                self.claim_cells(span)?;
                while table.column_widths.len() < end {
                    table.column_widths.push(0.0);
                    column_pcts.push(0.0);
                }
                if span == 1 {
                    if let Some(width) = properties.and_then(|n| n.child("tcW")) {
                        match width.attr("type") {
                            "" | "dxa" => {
                                if let Some(slot) = table.column_widths.get_mut(cells.len()) {
                                    if *slot == 0.0 {
                                        *slot = format::points(width.attr("w"), 0.0);
                                    }
                                }
                            }
                            "pct" => {
                                let pct =
                                    (xml::number(width.attr("w"), 0.0) / 5000.0).clamp(0.0, 1.0);
                                if pct > 0.0 {
                                    if let Some(slot) = column_pcts.get_mut(cells.len()) {
                                        if *slot == 0.0 {
                                            *slot = pct;
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                let mut cell_mar = tbl_cell_mar;
                if let Some(mar) = properties.and_then(|n| n.child("tcMar")) {
                    any_margin_declared |= apply_cell_margins(&mut cell_mar, mar);
                }
                let mut paragraphs = Vec::new();
                self.cell(cell, &mut paragraphs)?;
                // 单元格自身的 shd / vAlign / tcBorders 声明，按起始网格列登记
                styler.cell(row_num, start_col, properties, &self.styles);
                cells.push(paragraphs);
                cells.resize_with(end, Vec::new);
                row_paddings.resize(end, cell_mar);

                let v_merge = properties.and_then(|p| p.child("vMerge"));
                match v_merge {
                    Some(vm) if vm.attr("val") == "restart" => {
                        for c in start_col..=end_col {
                            if let Some((s_row, s_col, e_col)) =
                                active_v_merges.remove(&(c as usize))
                            {
                                if s_row < row_num.saturating_sub(1) || e_col > s_col {
                                    table.merges.push(CellRange {
                                        start_row: s_row,
                                        start_column: s_col,
                                        end_row: row_num.saturating_sub(1),
                                        end_column: e_col,
                                    });
                                }
                            }
                        }
                        active_v_merges.insert(start_col as usize, (row_num, start_col, end_col));
                        continued_in_row.push(start_col as usize);
                    }
                    Some(_) => {
                        active_v_merges
                            .entry(start_col as usize)
                            .or_insert((row_num, start_col, end_col));
                        continued_in_row.push(start_col as usize);
                    }
                    None => {
                        for c in start_col..=end_col {
                            if let Some((s_row, s_col, e_col)) =
                                active_v_merges.remove(&(c as usize))
                            {
                                if s_row < row_num.saturating_sub(1) || e_col > s_col {
                                    table.merges.push(CellRange {
                                        start_row: s_row,
                                        start_column: s_col,
                                        end_row: row_num.saturating_sub(1),
                                        end_column: e_col,
                                    });
                                }
                            }
                        }
                        if span > 1 {
                            table.merges.push(CellRange {
                                start_row: row_num,
                                start_column: start_col,
                                end_row: row_num,
                                end_column: end_col,
                            });
                        }
                    }
                }
            }
            let mut uncontinued = Vec::new();
            for &c in active_v_merges.keys() {
                if !continued_in_row.contains(&c) {
                    uncontinued.push(c);
                }
            }
            for c in uncontinued {
                if let Some((s_row, s_col, e_col)) = active_v_merges.remove(&c) {
                    if s_row < row_num.saturating_sub(1) || e_col > s_col {
                        table.merges.push(CellRange {
                            start_row: s_row,
                            start_column: s_col,
                            end_row: row_num.saturating_sub(1),
                            end_column: e_col,
                        });
                    }
                }
            }
            let end = cells.len() + after;
            self.pad(&mut cells, end)?;
            row_paddings.resize(end, tbl_cell_mar);
            while table.column_widths.len() < end {
                table.column_widths.push(0.0);
                column_pcts.push(0.0);
            }
            table.rows.push(cells);
            cell_paddings.push(row_paddings);
        }
        let total_rows = table.rows.len() as u32;
        for (_, (s_row, s_col, e_col)) in active_v_merges {
            if s_row < total_rows.saturating_sub(1) || e_col > s_col {
                table.merges.push(CellRange {
                    start_row: s_row,
                    start_column: s_col,
                    end_row: total_rows.saturating_sub(1),
                    end_column: e_col,
                });
            }
        }
        if table.column_widths.is_empty() {
            table.column_widths.push(0.0);
            column_pcts.push(0.0);
        }
        let col_count_final = table.column_widths.len();
        for row in &mut table.rows {
            self.pad(row, col_count_final)?;
        }
        for row_pad in &mut cell_paddings {
            row_pad.resize(col_count_final, tbl_cell_mar);
        }
        let count = u16::try_from(col_count_final)
            .map_err(|_| Error::Limit("DOCX table exceeds 32 columns"))?;
        let available = self.flow_width();
        let any_pct = column_pcts.iter().any(|&p| p > 0.0);
        if any_pct {
            for (width, &pct) in table.column_widths.iter_mut().zip(&column_pcts) {
                if *width <= 0.0 && pct > 0.0 {
                    *width = available * pct;
                }
            }
        }
        let has_explicit_widths = table.column_widths.iter().any(|&w| w > 0.0);
        let explicit_equal = has_explicit_widths && {
            let min_w = table
                .column_widths
                .iter()
                .copied()
                .fold(f32::INFINITY, f32::min);
            let max_w = table.column_widths.iter().copied().fold(0.0_f32, f32::max);
            min_w > 0.0 && (max_w - min_w) <= 1.0
        };
        for width in &mut table.column_widths {
            if *width <= 0.0 {
                *width = available / f32::from(count);
            }
        }
        let total: f32 = table.column_widths.iter().sum();
        let mut desired = total.min(available);
        if let Some(width) = tbl_pr.and_then(|n| n.child("tblW")) {
            let value = xml::number(width.attr("w"), 0.0);
            if value > 0.0 {
                desired = match width.attr("type") {
                    "" | "dxa" => (value / 20.0).clamp(1.0, available),
                    "pct" => (available * (value / 5000.0).min(1.0)).clamp(1.0, available),
                    _ => desired,
                };
            }
        }
        for width in &mut table.column_widths {
            *width = *width / total * desired;
        }
        // 非固定布局且列宽缺失或被机械均分时，按单元格内容做轻量自适应列宽分配，
        // 避免 `#` / `时间` / `支付` / `停车` 占据大片空白而长文本列被压扁。
        if !is_fixed_layout
            && (!has_explicit_widths || explicit_equal)
            && !any_pct
            && col_count_final >= 2
        {
            if let Some(fitted) = auto_fit_column_widths(&table.rows, &table.merges, desired) {
                table.column_widths = fitted;
            }
        }
        table.width = desired;
        if row_heights.iter().any(|&h| h > 0.0) {
            table.row_heights = row_heights;
        }
        if any_margin_declared
            && cell_paddings.iter().any(|row| {
                row.iter().any(|p| {
                    p.iter()
                        .zip(DEFAULT_CELL_PADDING)
                        .any(|(a, b)| (*a - b).abs() > 1e-3)
                })
            })
        {
            table.cell_paddings = cell_paddings;
        }
        // 行已补齐、merges 已收集完毕，按最终 rows × cols 结算三个样式矩阵
        let row_count = table.rows.len();
        let col_count = table.column_widths.len();
        let merges = std::mem::take(&mut table.merges);
        TableStyler::finish(
            &mut table,
            styler,
            &self.styles,
            row_count,
            col_count,
            &merges,
        );
        table.merges = merges;
        Ok(table)
    }

    fn cell(&mut self, parent: &Node, paragraphs: &mut Vec<Paragraph>) -> Result<()> {
        for node in &parent.children {
            match node.name.as_str() {
                "p" => {
                    for mut block in self.paragraph(node, true)? {
                        paragraphs.append(&mut block.paragraphs);
                    }
                }
                "tbl" => self.document.warn("Nested tables are omitted."),
                "drawing" => {
                    for image in self.drawings(node)? {
                        let img_para = Paragraph {
                            image: image.image,
                            image_width: Some(image.width),
                            image_height: Some(image.height),
                            ..Default::default()
                        };
                        paragraphs.push(img_para);
                    }
                }
                "sdt" => {
                    if let Some(content) = node.child("sdtContent") {
                        self.cell(content, paragraphs)?;
                    }
                }
                "AlternateContent" => {
                    if let Some(content) = alternate(node) {
                        self.cell(content, paragraphs)?;
                    }
                }
                name if skipped(name) => (),
                _ => self.cell(node, paragraphs)?,
            }
        }
        Ok(())
    }

    fn pad(&mut self, row: &mut Vec<Vec<Paragraph>>, count: usize) -> Result<()> {
        columns(count, self.package.limits())?;
        self.claim_cells(count.saturating_sub(row.len()))?;
        row.resize_with(count, Vec::new);
        Ok(())
    }

    fn claim_cells(&mut self, count: usize) -> Result<()> {
        if count > MAX_CELLS.saturating_sub(self.cells) {
            return Err(Error::Limit("DOCX exceeds 5000 table cells"));
        }
        self.cells += count;
        Ok(())
    }
}

fn grid_count(
    properties: Option<&Node>,
    name: &str,
    fallback: usize,
    limits: ParseLimits,
) -> Result<usize> {
    let count = match properties.and_then(|n| n.child(name)) {
        Some(node) => node
            .attr("val")
            .parse::<usize>()
            .map_err(|_| Error::Invalid("Invalid DOCX table grid count"))?
            .max(fallback),
        None => fallback,
    };
    columns(count, limits)?;
    Ok(count)
}

fn columns(count: usize, limits: ParseLimits) -> Result<()> {
    if count > limits.max_table_columns as usize {
        Err(LimitError::new(
            LimitKind::TableColumns,
            u64::from(limits.max_table_columns),
            count as u64,
        )
        .into())
    } else {
        Ok(())
    }
}

/// 将 `w:tblCellMar` / `w:tcMar` 覆盖到 `[top, right, bottom, left]`（point）。
///
/// 兼容 `left`/`right` 与 OOXML 逻辑方向 `start`/`end`；返回是否至少声明了一个有效边。
fn apply_cell_margins(target: &mut [f32; 4], node: &Node) -> bool {
    let mut changed = false;
    for (slot, names) in [
        (0usize, ["top", "top"]),
        (1usize, ["right", "end"]),
        (2usize, ["bottom", "bottom"]),
        (3usize, ["left", "start"]),
    ] {
        let edge = node
            .child(names[1])
            .filter(|n| !n.attr("w").is_empty() || n.attr("type") == "nil")
            .or_else(|| node.child(names[0]));
        let Some(edge) = edge else {
            continue;
        };
        if edge.attr("type") == "nil" {
            target[slot] = 0.0;
            changed = true;
            continue;
        }
        let raw = edge.attr("w");
        if raw.is_empty() {
            continue;
        }
        if matches!(edge.attr("type"), "" | "dxa" | "auto") {
            target[slot] = format::points(raw, target[slot]).clamp(0.0, 200.0);
            changed = true;
        } else if edge.attr("type") == "pt" {
            let value = xml::number(raw, target[slot]);
            if value.is_finite() {
                target[slot] = value.clamp(0.0, 200.0);
                changed = true;
            }
        }
    }
    changed
}

/// 根据单元格内容估算合理的列宽比例，解决 Markdown/脚本生成等宽表格时
/// 短列大面积留白而长文本列被压扁的问题。
///
/// 当各列估算权重差异不明显（最大/最小 < 1.35）时返回 `None`，保持原均分结果不变。
fn auto_fit_column_widths(
    rows: &[Vec<Vec<Paragraph>>],
    merges: &[CellRange],
    available: f32,
) -> Option<Vec<f32>> {
    let cols = rows.first()?.len();
    if cols < 2 || available <= 0.0 || !available.is_finite() {
        return None;
    }

    let mut header_w = vec![0.0_f32; cols];
    let mut max_w = vec![0.0_f32; cols];
    let mut sum_w = vec![0.0_f32; cols];
    let mut count_w = vec![0_u32; cols];
    let mut token_w = vec![0.0_f32; cols];

    for (r_idx, row) in rows.iter().enumerate() {
        let r = u32::try_from(r_idx).unwrap_or(u32::MAX);
        for (c_idx, cell) in row.iter().enumerate().take(cols) {
            let c = u32::try_from(c_idx).unwrap_or(u32::MAX);
            // 跳过被横向合并覆盖的单元格，避免跨列标题虚增首列宽度
            let horizontally_merged = merges.iter().any(|m| {
                r >= m.start_row
                    && r <= m.end_row
                    && c >= m.start_column
                    && c <= m.end_column
                    && m.end_column > m.start_column
            });
            if horizontally_merged {
                continue;
            }
            let (cell_max_line, cell_max_token) = cell_visual_metrics(cell);
            if cell_max_line <= 0.0 {
                continue;
            }
            if r_idx == 0 {
                header_w[c_idx] = header_w[c_idx].max(cell_max_line.min(14.0));
            }
            max_w[c_idx] = max_w[c_idx].max(cell_max_line);
            sum_w[c_idx] += cell_max_line;
            count_w[c_idx] += 1;
            token_w[c_idx] = token_w[c_idx].max(cell_max_token.min(14.0));
        }
    }

    let mut weights = vec![0.0_f32; cols];
    for c in 0..cols {
        if count_w[c] == 0 {
            weights[c] = 3.0;
            continue;
        }
        let avg = sum_w[c] / count_w[c] as f32;
        if max_w[c] <= 4.5 && header_w[c] <= 4.5 {
            // 短标签列（如 `#`、`1`、`免费`）保持紧凑
            weights[c] = (max_w[c] * 1.15).max(2.4);
        } else {
            // 长文本列按平方根平滑放大，既保证充足阅读宽度，也不压垮相邻短列
            let typical = avg.max(header_w[c]).max(token_w[c] * 0.9);
            let sublinear = max_w[c].sqrt() * 2.6;
            weights[c] = typical.max(sublinear).max(3.2);
        }
    }

    let min_weight = weights.iter().copied().fold(f32::INFINITY, f32::min);
    let max_weight = weights.iter().copied().fold(0.0_f32, f32::max);
    if !min_weight.is_finite() || min_weight <= 0.0 || max_weight / min_weight < 1.35 {
        return None;
    }

    // 给定最小列宽下限，并让短表头与短内容列（如「到店付」「09:30–12:00」「约 150–180 元」）尽量不折成孤字
    let hard_min = (available / cols as f32).min(28.0);
    let total_weight: f32 = weights.iter().sum();
    let mut widths: Vec<f32> = weights
        .iter()
        .map(|w| w / total_weight * available)
        .collect();
    let mut pinned = vec![false; cols];
    let mut floors = vec![hard_min; cols];
    for c in 0..cols {
        let short_content = if max_w[c] > 0.0 && max_w[c] <= 12.0 {
            max_w[c]
        } else {
            0.0
        };
        let target_em = header_w[c].max(short_content);
        if target_em > 0.0 && target_em <= 12.0 {
            let short_floor = (target_em * 5.9 + 16.0).min(available * 0.24);
            floors[c] = floors[c].max(short_floor);
        }
    }
    let floor_sum: f32 = floors.iter().sum();
    if floor_sum < available {
        // 迭代锁定触底列，将剩余空间按权重分给未锁定列
        for _ in 0..cols {
            let mut changed = false;
            let mut free_weight = 0.0_f32;
            let mut remaining = available;
            for c in 0..cols {
                if pinned[c] {
                    remaining -= widths[c];
                } else {
                    free_weight += weights[c];
                }
            }
            if free_weight <= 0.0 || remaining <= 0.0 {
                break;
            }
            for c in 0..cols {
                if pinned[c] {
                    continue;
                }
                let share = weights[c] / free_weight * remaining;
                if share < floors[c] {
                    widths[c] = floors[c];
                    pinned[c] = true;
                    changed = true;
                } else {
                    widths[c] = share;
                }
            }
            if !changed {
                break;
            }
        }
    } else {
        for width in &mut widths {
            *width = width.max(hard_min);
        }
        let sum: f32 = widths.iter().sum();
        if sum > 0.0 {
            for width in &mut widths {
                *width = *width / sum * available;
            }
        }
    }

    Some(widths)
}

fn cell_visual_metrics(paragraphs: &[Paragraph]) -> (f32, f32) {
    let mut max_line = 0.0_f32;
    let mut max_token = 0.0_f32;
    for paragraph in paragraphs {
        if paragraph.image.is_some() {
            if let Some(w) = paragraph.image_width {
                if w > 0.0 && w.is_finite() {
                    max_line = max_line.max((w / 10.0).min(24.0));
                }
            }
        }
        let mut text = String::new();
        if !paragraph.bullet.is_empty() {
            text.push_str(&paragraph.bullet);
        }
        for run in &paragraph.runs {
            text.push_str(&run.text);
        }
        for line in text.split('\n') {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (lw, tw) = line_visual_width(trimmed);
            max_line = max_line.max(lw);
            max_token = max_token.max(tw);
        }
    }
    (max_line, max_token)
}

fn line_visual_width(line: &str) -> (f32, f32) {
    let mut total = 0.0_f32;
    let mut max_token = 0.0_f32;
    for token in line.split_whitespace() {
        let is_url = token.starts_with("http://") || token.starts_with("https://");
        let raw_w: f32 = token.chars().map(char_visual_width).sum();
        let clamped_w = if is_url { raw_w.min(24.0) } else { raw_w };
        if total > 0.0 {
            total += 0.5;
        }
        total += clamped_w;
        max_token = max_token.max(clamped_w);
    }
    (total, max_token)
}

fn char_visual_width(ch: char) -> f32 {
    if is_east_asian_char(ch) {
        1.9
    } else if matches!(ch, 'M' | 'W' | 'm' | 'w' | '@' | '%' | '→' | '—' | '–') {
        1.15
    } else if ch.is_ascii_uppercase() {
        1.05
    } else if ch.is_ascii_punctuation() || matches!(ch, 'i' | 'l' | 'I' | '1') {
        0.7
    } else {
        0.95
    }
}
