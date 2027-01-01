//! Isolated prototype for the checked Kronecker product of exact-number matrices (#408).
//! Zero external dependencies, zero unsafe, no I/O, no new public syntax.

use vilok::decimal::Decimal;
use vilok::matrix_prototype::{Matrix, MatrixLimits};

/// Result `(rows, columns)` for two `(rows, columns)` shapes, without allocating.
/// Checks for zero rows or columns, then size overflow, then output limits, then work
/// (one unit per multiplication).
pub fn kronecker_shape(
    left: (usize, usize),
    right: (usize, usize),
    limits: MatrixLimits,
    max_work: usize,
) -> Result<(usize, usize), String> {
    for (name, (rows, columns)) in [("left", left), ("right", right)] {
        for (dimension, count) in [("row", rows), ("column", columns)] {
            if count == 0 {
                return Err(format!(
                    "Kronecker product {name} matrix must have at least one {dimension}"
                ));
            }
        }
    }
    let rows = left
        .0
        .checked_mul(right.0)
        .ok_or_else(|| "Kronecker product row count overflow".to_string())?;
    let columns = left
        .1
        .checked_mul(right.1)
        .ok_or_else(|| "Kronecker product column count overflow".to_string())?;
    let cells = rows
        .checked_mul(columns)
        .ok_or_else(|| "Kronecker product cell count overflow".to_string())?;
    for (name, count, limit) in [
        ("row", rows, limits.max_rows),
        ("column", columns, limits.max_columns),
        ("cell", cells, limits.max_elements),
    ] {
        if count > limit {
            return Err(format!(
                "Kronecker product {name} count {count} exceeds limit {limit}"
            ));
        }
    }
    // Each result cell takes exactly one multiplication.
    if cells > max_work {
        return Err(format!(
            "Kronecker product needs {cells} multiplication(s), exceeding work limit {max_work}"
        ));
    }
    Ok((rows, columns))
}

/// Kronecker product: each cell of `left` is replaced by that cell times all of `right`.
/// Returns a new row-major matrix, or an error and no partial result.
pub fn kronecker(
    left: &Matrix,
    right: &Matrix,
    limits: MatrixLimits,
    max_work: usize,
) -> Result<Matrix, String> {
    let (rows, columns) = kronecker_shape(
        (left.rows(), left.columns()),
        (right.rows(), right.columns()),
        limits,
        max_work,
    )?;
    let mut result = Matrix::filled(rows, columns, Decimal::ZERO, limits)?;
    for left_row in 1..=left.rows() {
        for right_row in 1..=right.rows() {
            let row = (left_row - 1) * right.rows() + right_row;
            for left_column in 1..=left.columns() {
                let factor = left.get(left_row, left_column)?;
                for right_column in 1..=right.columns() {
                    let column = (left_column - 1) * right.columns() + right_column;
                    let value = factor
                        .checked_mul(right.get(right_row, right_column)?)
                        .map_err(|error| {
                            format!("Kronecker product row {row}, column {column}: {error}")
                        })?;
                    result.set(row, column, value)?;
                }
            }
        }
    }
    Ok(result)
}
