//! Proposal-only bounded CSV row-range export for typed tables.
//!
//! This module is intentionally not wired into the language syntax, host
//! functions, or `csv.format`. It prototypes the semantics proposed for
//! issue #382 on top of the existing isolated typed-table prototype so the
//! range, limit, and escaping rules can be reviewed before any public
//! surface is added.

use crate::csv_prototype::CsvLimits;
pub use crate::table_prototype::{Cell, Table};
use std::borrow::Cow;
use std::fmt;

/// A one-based row range over the data rows of a typed table.
///
/// `start_row` counts data rows only; the header is always emitted and is
/// not row 1. `row_count` may extend past the final row, in which case the
/// range is clamped to the rows that exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CsvRowRange {
    pub start_row: usize,
    pub row_count: usize,
}

impl CsvRowRange {
    pub const fn new(start_row: usize, row_count: usize) -> Self {
        Self {
            start_row,
            row_count,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CsvRangeError {
    EmptySchema,
    InvalidRange {
        start_row: usize,
        row_count: usize,
        total_rows: usize,
    },
    TooManyColumns {
        actual: usize,
        limit: usize,
    },
    TooManyRows {
        actual: usize,
        limit: usize,
    },
    CellTooLarge {
        actual: usize,
        limit: usize,
    },
    OutputTooLarge {
        actual: usize,
        limit: usize,
    },
    WorkLimitExceeded {
        actual: usize,
        limit: usize,
    },
    Overflow,
}

impl fmt::Display for CsvRangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySchema => write!(f, "csv table schema must not be empty"),
            Self::InvalidRange {
                start_row,
                row_count,
                total_rows,
            } => write!(
                f,
                "invalid csv row range start {start_row} count {row_count} for {total_rows} data rows"
            ),
            Self::TooManyColumns { actual, limit } => {
                write!(f, "csv table has {actual} columns, limit is {limit}")
            }
            Self::TooManyRows { actual, limit } => {
                write!(f, "csv range selects {actual} rows, limit is {limit}")
            }
            Self::CellTooLarge { actual, limit } => {
                write!(f, "csv cell is {actual} bytes, limit is {limit}")
            }
            Self::OutputTooLarge { actual, limit } => {
                write!(f, "csv output is {actual} bytes, limit is {limit}")
            }
            Self::WorkLimitExceeded { actual, limit } => {
                write!(f, "csv range work is {actual}, limit is {limit}")
            }
            Self::Overflow => write!(f, "csv range size calculation overflowed"),
        }
    }
}

impl std::error::Error for CsvRangeError {}

fn cell_text(cell: &Cell) -> Cow<'_, str> {
    match cell {
        Cell::Text(value) | Cell::Number(value) => Cow::Borrowed(value),
        Cell::Flag(true) => Cow::Borrowed("true"),
        Cell::Flag(false) => Cow::Borrowed("false"),
    }
}

fn needs_quotes(value: &str) -> bool {
    value.contains([',', '"', '\n', '\r'])
}

/// Exact escaped UTF-8 byte length of one field, including surrounding
/// quotes and doubled quotes when quoting is required.
fn escaped_len(value: &str) -> Result<usize, CsvRangeError> {
    if !needs_quotes(value) {
        return Ok(value.len());
    }
    let quotes = value.bytes().filter(|byte| *byte == b'"').count();
    value
        .len()
        .checked_add(2)
        .and_then(|len| len.checked_add(quotes))
        .ok_or(CsvRangeError::Overflow)
}

fn write_field(output: &mut String, value: &str) {
    if !needs_quotes(value) {
        output.push_str(value);
        return;
    }
    output.push('"');
    for ch in value.chars() {
        if ch == '"' {
            output.push('"');
        }
        output.push(ch);
    }
    output.push('"');
}

struct Budget {
    bytes: usize,
    work: usize,
    limits: CsvLimits,
}

impl Budget {
    fn add_bytes(&mut self, amount: usize) -> Result<(), CsvRangeError> {
        self.bytes = self
            .bytes
            .checked_add(amount)
            .ok_or(CsvRangeError::Overflow)?;
        if self.bytes > self.limits.max_bytes {
            return Err(CsvRangeError::OutputTooLarge {
                actual: self.bytes,
                limit: self.limits.max_bytes,
            });
        }
        // One work unit per output byte plus one per visited cell (added
        // separately in `add_cell`). Checking as we scan keeps the work
        // bounded by the limit instead of by the size of the whole table.
        self.work = self
            .work
            .checked_add(amount)
            .ok_or(CsvRangeError::Overflow)?;
        self.check_work()
    }

    fn add_cell(&mut self, value: &str) -> Result<(), CsvRangeError> {
        if value.len() > self.limits.max_cell_len {
            return Err(CsvRangeError::CellTooLarge {
                actual: value.len(),
                limit: self.limits.max_cell_len,
            });
        }
        self.work = self.work.checked_add(1).ok_or(CsvRangeError::Overflow)?;
        self.check_work()?;
        self.add_bytes(escaped_len(value)?)
    }

    fn check_work(&self) -> Result<(), CsvRangeError> {
        if self.work > self.limits.max_work {
            return Err(CsvRangeError::WorkLimitExceeded {
                actual: self.work,
                limit: self.limits.max_work,
            });
        }
        Ok(())
    }
}

/// Serialize the header plus the selected data rows of `table` as CSV.
///
/// Semantics:
/// - Rows are one-based over data rows; the header is always emitted.
/// - An empty table accepts only `start_row == 1, row_count == 0`.
/// - A non-empty table accepts `start_row` up to `total_rows + 1`; the
///   one-past-the-end start accepts only `row_count == 0` (header only).
/// - A range extending past the final row is clamped to a partial range.
/// - Lines are joined with `\n` and there is no trailing newline, matching
///   the existing typed-table prototype.
///
/// Only the header and selected rows are scanned or copied. The exact
/// escaped output size and the work (output bytes plus visited cells) are
/// checked with checked arithmetic against `limits` before the output
/// string is allocated.
pub fn format_table_range(
    table: &Table,
    range: CsvRowRange,
    limits: CsvLimits,
) -> Result<String, CsvRangeError> {
    let schema = table.schema();
    if schema.is_empty() {
        return Err(CsvRangeError::EmptySchema);
    }
    if schema.len() > limits.max_columns {
        return Err(CsvRangeError::TooManyColumns {
            actual: schema.len(),
            limit: limits.max_columns,
        });
    }

    let rows = table.rows();
    let total_rows = rows.len();
    let invalid = || CsvRangeError::InvalidRange {
        start_row: range.start_row,
        row_count: range.row_count,
        total_rows,
    };
    if range.start_row == 0 {
        return Err(invalid());
    }
    let selected = if total_rows == 0 {
        if range.start_row != 1 || range.row_count != 0 {
            return Err(invalid());
        }
        0
    } else if range.start_row == total_rows + 1 {
        if range.row_count != 0 {
            return Err(invalid());
        }
        0
    } else if range.start_row > total_rows + 1 {
        return Err(invalid());
    } else {
        let available = total_rows - (range.start_row - 1);
        range.row_count.min(available)
    };
    if selected > limits.max_rows {
        return Err(CsvRangeError::TooManyRows {
            actual: selected,
            limit: limits.max_rows,
        });
    }

    let start_index = range.start_row - 1;
    let selected_rows = &rows[start_index..start_index + selected];

    // Measure first: exact escaped bytes for header, commas, and LF joins,
    // plus work, all before allocating the output.
    let mut budget = Budget {
        bytes: 0,
        work: 0,
        limits,
    };
    for (index, column) in schema.iter().enumerate() {
        if index > 0 {
            budget.add_bytes(1)?; // comma
        }
        budget.add_cell(&column.name)?;
    }
    for row in selected_rows {
        budget.add_bytes(1)?; // LF before each data row
        for (index, cell) in row.iter().enumerate() {
            if index > 0 {
                budget.add_bytes(1)?; // comma
            }
            budget.add_cell(&cell_text(cell))?;
        }
    }

    let mut output = String::with_capacity(budget.bytes);
    for (index, column) in schema.iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        write_field(&mut output, &column.name);
    }
    for row in selected_rows {
        output.push('\n');
        for (index, cell) in row.iter().enumerate() {
            if index > 0 {
                output.push(',');
            }
            write_field(&mut output, &cell_text(cell));
        }
    }
    debug_assert_eq!(output.len(), budget.bytes);
    Ok(output)
}
