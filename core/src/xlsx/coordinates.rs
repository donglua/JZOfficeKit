use super::unsigned;
use crate::limits::{LimitError, LimitKind, ParseLimits};
use crate::model::CellRange;
use crate::{Error, Result};

pub(super) fn coordinate(value: &str, limits: ParseLimits) -> Result<(u32, u32)> {
    let split = value.bytes().take_while(u8::is_ascii_uppercase).count();
    let (letters, digits) = value.split_at(split);
    if letters.is_empty() || digits.starts_with('0') {
        return Err(Error::Invalid("Invalid XLSX cell reference"));
    }
    // 列字母按 u64 累加并饱和，超长字母串不会溢出回绕成小列号
    let mut column = 0_u64;
    for byte in letters.bytes() {
        column = column
            .saturating_mul(26)
            .saturating_add(u64::from(byte - b'A') + 1);
    }
    if column > u64::from(limits.max_sheet_columns) {
        return Err(LimitError::new(
            LimitKind::SheetColumns,
            u64::from(limits.max_sheet_columns),
            column,
        )
        .into());
    }
    let row = unsigned(digits)?;
    Ok((
        row_index(row, limits)?,
        column_index(u32::try_from(column).unwrap_or(u32::MAX), limits)?,
    ))
}

pub(super) fn row_index(value: u32, limits: ParseLimits) -> Result<u32> {
    if value == 0 {
        return Err(Error::Invalid("XLSX row is zero"));
    }
    if value > limits.max_sheet_rows {
        return Err(LimitError::new(
            LimitKind::SheetRows,
            u64::from(limits.max_sheet_rows),
            u64::from(value),
        )
        .into());
    }
    Ok(value - 1)
}

pub(super) fn column_index(value: u32, limits: ParseLimits) -> Result<u32> {
    if value == 0 {
        return Err(Error::Invalid("XLSX column is zero"));
    }
    if value > limits.max_sheet_columns {
        return Err(LimitError::new(
            LimitKind::SheetColumns,
            u64::from(limits.max_sheet_columns),
            u64::from(value),
        )
        .into());
    }
    Ok(value - 1)
}

pub(super) fn range(value: &str, limits: ParseLimits) -> Result<CellRange> {
    let (start, end) = value
        .split_once(':')
        .ok_or(Error::Invalid("Invalid XLSX merge range"))?;
    let (start_row, start_column) = coordinate(start, limits)?;
    let (end_row, end_column) = coordinate(end, limits)?;
    if start_row > end_row || start_column > end_column {
        return Err(Error::Invalid("Reversed XLSX merge range"));
    }
    Ok(CellRange {
        start_row,
        start_column,
        end_row,
        end_column,
    })
}

pub(super) fn overlaps(a: &CellRange, b: &CellRange) -> bool {
    a.start_row <= b.end_row
        && a.end_row >= b.start_row
        && a.start_column <= b.end_column
        && a.end_column >= b.start_column
}
