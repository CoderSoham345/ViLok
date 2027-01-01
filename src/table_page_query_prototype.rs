//! Isolated, bounded stable page-query prototype for typed tables.
//!
//! Proposal only: no public ViLok syntax, no host I/O, no new dependency and
//! no change to the approved table runtime, the CSV range export or the
//! table projections. A caller names one typed sort column, an explicit
//! page size and a one-based page index, and receives only that page.
//!
//! Tie rule: rows whose sort keys compare equal keep their original table
//! order in both directions. Descending reverses the key order only, never
//! the order of equal rows, so paging through duplicates is deterministic.
//!
//! Page rules: page size and page index must both be at least 1. An empty
//! table has zero pages, and page 1 is its only valid page, returning no
//! rows. The final page may be partial. A page index past the final page
//! (or past page 1 of an empty table) is rejected instead of returning an
//! empty page, so a caller cannot silently page past the end.
//!
//! Bounds are checked before the work they limit: the scan bound rejects a
//! table with too many rows before sorting, the comparison bound rejects a
//! sort whose worst-case comparison count exceeds the budget before any
//! comparison runs, and the output bounds reject an oversized page before
//! any row is cloned.

#![forbid(unsafe_code)]

use std::cmp::Ordering;

use crate::table_prototype::{Cell, ColumnKind, Table};

/// Which way the sort key runs. Equal keys keep original order either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    Ascending,
    Descending,
}

/// A typed sort key: one named column plus a direction. The column must
/// exist and be a text or number column; flag columns have no total order
/// in the existing table query prototype, so they are rejected here too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortKey {
    pub column: String,
    pub direction: SortDirection,
}

impl SortKey {
    pub fn ascending(column: &str) -> Self {
        Self {
            column: column.to_string(),
            direction: SortDirection::Ascending,
        }
    }

    pub fn descending(column: &str) -> Self {
        Self {
            column: column.to_string(),
            direction: SortDirection::Descending,
        }
    }
}

/// An explicit page request. `page_index` is one-based, matching the
/// one-based row positions of the table prototype.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    pub page_size: usize,
    pub page_index: usize,
}

/// Scan, comparison and output bounds for one page query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageBudget {
    /// Most table rows the query may scan and sort.
    pub max_scan_rows: usize,
    /// Most key comparisons the sort may need in the worst case.
    pub max_comparisons: usize,
    /// Most rows one page may return; also caps the requested page size.
    pub max_output_rows: usize,
    /// Most cell bytes one page may return.
    pub max_output_bytes: usize,
}

impl Default for PageBudget {
    fn default() -> Self {
        Self {
            max_scan_rows: 512,
            max_comparisons: 8_192,
            max_output_rows: 512,
            max_output_bytes: 65_536,
        }
    }
}

/// One page of a stable sorted table, with the totals a caller needs to
/// decide whether another page exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub rows: Vec<Vec<Cell>>,
    pub page_index: usize,
    pub page_size: usize,
    pub total_rows: usize,
    /// Zero for an empty table, otherwise the count of pages at this size.
    pub total_pages: usize,
    pub has_previous: bool,
    pub has_next: bool,
}

/// Returns one bounded, stably sorted page of `table` without changing it.
///
/// Number keys compare by exact decimal value, so `2` sorts before `10`
/// and `12.5` ties with `12.50`. Text keys compare lexicographically.
pub fn page_query(
    table: &Table,
    sort: &SortKey,
    request: PageRequest,
    budget: PageBudget,
) -> Result<Page, String> {
    if request.page_size == 0 {
        return Err("page size must be at least 1".to_string());
    }
    if request.page_index == 0 {
        return Err("page index is one-based and must be at least 1".to_string());
    }
    if request.page_size > budget.max_output_rows {
        return Err(format!(
            "page size {} exceeds output row limit {}",
            request.page_size, budget.max_output_rows
        ));
    }
    let total_rows = table.row_count();
    if total_rows > budget.max_scan_rows {
        return Err(format!(
            "scan row count {total_rows} exceeds limit {}",
            budget.max_scan_rows
        ));
    }
    let column_index = table
        .schema()
        .iter()
        .position(|column| column.name == sort.column)
        .ok_or_else(|| format!("unknown column {:?}", sort.column))?;
    if table.schema()[column_index].kind == ColumnKind::Flag {
        return Err(format!(
            "cannot sort by flag column {:?}: no total order defined",
            sort.column
        ));
    }
    let comparison_bound = worst_case_comparisons(total_rows);
    if comparison_bound > budget.max_comparisons {
        return Err(format!(
            "sort of {total_rows} rows needs up to {comparison_bound} comparisons, \
             exceeding limit {}",
            budget.max_comparisons
        ));
    }

    let total_pages = total_rows.div_ceil(request.page_size);
    let last_valid_page = total_pages.max(1);
    if request.page_index > last_valid_page {
        return Err(format!(
            "page {} is outside the result; valid pages are 1 through {last_valid_page}",
            request.page_index
        ));
    }

    // Stable sort of row positions, so equal keys keep original order and
    // only the requested page is ever cloned.
    let rows = table.rows();
    let mut order: Vec<usize> = (0..total_rows).collect();
    order.sort_by(|&left, &right| {
        let key_order = compare_cells(&rows[left][column_index], &rows[right][column_index]);
        match sort.direction {
            SortDirection::Ascending => key_order,
            SortDirection::Descending => key_order.reverse(),
        }
    });

    let start = (request.page_index - 1) * request.page_size;
    let end = (start + request.page_size).min(total_rows);
    let page_positions = &order[start..end];

    let mut output_bytes = 0usize;
    for &position in page_positions {
        for cell in &rows[position] {
            output_bytes = output_bytes
                .checked_add(cell.byte_size())
                .ok_or_else(|| "page byte size overflow".to_string())?;
            if output_bytes > budget.max_output_bytes {
                return Err(format!(
                    "page size exceeds output byte limit {}",
                    budget.max_output_bytes
                ));
            }
        }
    }

    Ok(Page {
        rows: page_positions
            .iter()
            .map(|&position| rows[position].clone())
            .collect(),
        page_index: request.page_index,
        page_size: request.page_size,
        total_rows,
        total_pages,
        has_previous: request.page_index > 1,
        has_next: request.page_index < total_pages,
    })
}

/// Upper bound on comparisons for a stable merge sort of `rows` rows:
/// `rows * ceil(log2(rows))`, and zero below two rows. Checking the bound
/// before sorting keeps the comparison budget deterministic.
fn worst_case_comparisons(rows: usize) -> usize {
    if rows < 2 {
        return 0;
    }
    let levels = usize::BITS - (rows - 1).leading_zeros();
    rows * levels as usize
}

fn compare_cells(left: &Cell, right: &Cell) -> Ordering {
    match (left, right) {
        (Cell::Text(left), Cell::Text(right)) => left.cmp(right),
        (Cell::Number(left), Cell::Number(right)) => compare_exact_decimals(left, right),
        // Schema validation keeps one kind per column and flag columns are
        // rejected before sorting, so no other pairing can reach here.
        _ => Ordering::Equal,
    }
}

/// Compares two exact decimal strings by value, without floating point.
/// Inputs are already validated by the table prototype, so each is an
/// optional minus sign, digits, and an optional fractional part.
fn compare_exact_decimals(left: &str, right: &str) -> Ordering {
    let (left_sign, left_magnitude) = split_sign(left);
    let (right_sign, right_magnitude) = split_sign(right);
    match left_sign.cmp(&right_sign) {
        Ordering::Equal => {}
        ordering => return ordering,
    }
    if left_sign == 0 {
        return Ordering::Equal;
    }
    let magnitude_order = compare_magnitudes(left_magnitude, right_magnitude);
    if left_sign < 0 {
        magnitude_order.reverse()
    } else {
        magnitude_order
    }
}

/// Returns -1, 0 or 1 for the sign (zero in any spelling is 0) and the
/// unsigned remainder of the value.
fn split_sign(value: &str) -> (i8, &str) {
    let (negative, magnitude) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    let is_zero = magnitude.bytes().all(|byte| byte == b'0' || byte == b'.');
    if is_zero {
        (0, magnitude)
    } else if negative {
        (-1, magnitude)
    } else {
        (1, magnitude)
    }
}

fn compare_magnitudes(left: &str, right: &str) -> Ordering {
    let (left_integer, left_fraction) = split_decimal(left);
    let (right_integer, right_fraction) = split_decimal(right);
    let left_integer = left_integer.trim_start_matches('0');
    let right_integer = right_integer.trim_start_matches('0');
    match left_integer.len().cmp(&right_integer.len()) {
        Ordering::Equal => {}
        ordering => return ordering,
    }
    match left_integer.cmp(right_integer) {
        Ordering::Equal => {}
        ordering => return ordering,
    }
    let fraction_len = left_fraction.len().max(right_fraction.len());
    for index in 0..fraction_len {
        let left_digit = left_fraction.as_bytes().get(index).copied().unwrap_or(b'0');
        let right_digit = right_fraction
            .as_bytes()
            .get(index)
            .copied()
            .unwrap_or(b'0');
        match left_digit.cmp(&right_digit) {
            Ordering::Equal => {}
            ordering => return ordering,
        }
    }
    Ordering::Equal
}

fn split_decimal(value: &str) -> (&str, &str) {
    match value.split_once('.') {
        Some((integer, fraction)) => (integer, fraction),
        None => (value, ""),
    }
}
