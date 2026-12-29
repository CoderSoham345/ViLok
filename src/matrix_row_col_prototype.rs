//! Isolated prototype for checked matrix row and column extraction and atomic replacement (#270).
//! Zero external dependencies, zero unsafe, no I/O, no new public syntax.

use crate::decimal::Decimal;
use crate::matrix_prototype::Matrix;

/// Extract row `row` (1-based) as an owned `Vec<Decimal>` with no aliasing.
pub fn extract_row(matrix: &Matrix, row: usize) -> Result<Vec<Decimal>, String> {
    if row == 0 || row > matrix.rows() {
        return Err(format!(
            "row {row} is out of bounds for matrix with {} row(s)",
            matrix.rows()
        ));
    }
    let cols = matrix.columns();
    let mut out = Vec::with_capacity(cols);
    for col in 1..=cols {
        out.push(matrix.get(row, col)?);
    }
    Ok(out)
}

/// Extract column `column` (1-based) as an owned `Vec<Decimal>` with no aliasing.
pub fn extract_column(matrix: &Matrix, column: usize) -> Result<Vec<Decimal>, String> {
    if column == 0 || column > matrix.columns() {
        return Err(format!(
            "column {column} is out of bounds for matrix with {} column(s)",
            matrix.columns()
        ));
    }
    let rows = matrix.rows();
    let mut out = Vec::with_capacity(rows);
    for row in 1..=rows {
        out.push(matrix.get(row, column)?);
    }
    Ok(out)
}

/// Atomically replace row `row` (1-based) with `values`.
/// Validates bounds and exact length before mutating `matrix`.
pub fn replace_row(matrix: &mut Matrix, row: usize, values: &[Decimal]) -> Result<(), String> {
    if row == 0 || row > matrix.rows() {
        return Err(format!(
            "row {row} is out of bounds for matrix with {} row(s)",
            matrix.rows()
        ));
    }
    if values.len() != matrix.columns() {
        return Err(format!(
            "row replacement expected {} value(s), got {}",
            matrix.columns(),
            values.len()
        ));
    }
    for (idx, val) in values.iter().enumerate() {
        matrix.set(row, idx + 1, *val)?;
    }
    Ok(())
}

/// Atomically replace column `column` (1-based) with `values`.
/// Validates bounds and exact length before mutating `matrix`.
pub fn replace_column(
    matrix: &mut Matrix,
    column: usize,
    values: &[Decimal],
) -> Result<(), String> {
    if column == 0 || column > matrix.columns() {
        return Err(format!(
            "column {column} is out of bounds for matrix with {} column(s)",
            matrix.columns()
        ));
    }
    if values.len() != matrix.rows() {
        return Err(format!(
            "column replacement expected {} value(s), got {}",
            matrix.rows(),
            values.len()
        ));
    }
    for (idx, val) in values.iter().enumerate() {
        matrix.set(idx + 1, column, *val)?;
    }
    Ok(())
}
