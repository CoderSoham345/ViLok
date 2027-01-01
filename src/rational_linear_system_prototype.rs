//! Isolated, bounded exact rational linear-system solver prototype (#461).
//!
//! # Model
//! Solves `A * x = b` over exact rational [`Fraction`] values (reusing
//! [`rational_fraction_prototype::Fraction`] and [`vilok::matrix_prototype::MatrixLimits`])
//! using exact Gauss–Jordan reduced row echelon form (RREF), without floating-point
//! arithmetic, host I/O, or new ViLok syntax.
//!
//! # Deterministic Behavior & Classification
//! - **Deterministic Pivot Order**: Columns are processed left-to-right (`0..cols`). For each
//!   column, the solver scans `pivot_row..rows` top-to-bottom and picks the first non-zero
//!   entry as the pivot, swapping rows deterministically.
//! - **Classification**:
//!   - [`SystemSolution::Unique`]: `rank == cols` and all zeroed rows have `b[r] == 0`.
//!   - [`SystemSolution::Underdetermined`]: `rank < cols` and all zeroed rows have `b[r] == 0`;
//!     reports `rank`, `pivot_columns`, `free_columns`, and the canonical `particular_solution`
//!     (with all free variables set to `0`).
//!   - [`SystemSolution::Inconsistent`]: any zeroed row `r >= rank` has `b[r] != 0`.
//! - No silent rounding or partial result: every arithmetic step uses exact `Fraction::add`,
//!   `sub`, `mul`, and `div` with `FractionLimits::magnitude` checked at every intermediate.
//!
//! # Algorithmic Complexity & Resource Limits
//! - `O(R * C * min(R, C))` exact rational operations for an `R x C` matrix `A`.
//! - Shape and total element count (`R * (C + 1)`) are bounded by [`MatrixLimits`].
//! - Coefficient growth and intermediate arithmetic are bounded by [`FractionLimits::magnitude`].
//! - Every validation, pivot scan, row swap, normalization, and elimination step charges
//!   `limits.max_work`.
//!
//! # Failure Semantics & Limitations
//! - Fails atomically with [`LinearSystemError`] on zero dimensions, ragged rows, RHS length
//!   mismatch, shape/element limits, coefficient/intermediate overflow, or work exhaustion.
//! - Prototype-only: uses `i64`-backed reduced `Fraction`s, so intermediate products whose
//!   reduced numerator or denominator exceeds `limits.fraction.magnitude` or `i64` fail
//!   explicitly rather than switching to arbitrary-precision bigints.

#![forbid(unsafe_code)]

#[allow(dead_code)]
#[path = "rational_fraction_prototype.rs"]
pub mod rational_fraction_prototype;

use rational_fraction_prototype::{Error as FractionError, Fraction, Limits as FractionLimits};
use vilok::matrix_prototype::MatrixLimits;

#[derive(Clone, Copy)]
pub struct LinearSystemLimits {
    pub matrix: MatrixLimits,
    pub fraction: FractionLimits,
    pub max_work: usize,
}

impl Default for LinearSystemLimits {
    fn default() -> Self {
        Self {
            matrix: MatrixLimits {
                max_rows: 64,
                max_columns: 64,
                max_elements: 4_160,
            },
            fraction: FractionLimits {
                magnitude: 1_000_000_000_000,
                places: 10,
            },
            max_work: 200_000,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum LinearSystemError {
    ZeroDimensions,
    RaggedMatrix {
        row: usize,
        expected: usize,
        actual: usize,
    },
    RhsLengthMismatch {
        rows: usize,
        rhs_len: usize,
    },
    CoefficientGrowth(FractionError),
    LimitExceeded(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemSolution {
    Unique {
        rank: usize,
        solution: Vec<Fraction>,
        rref_matrix: Vec<Vec<Fraction>>,
        rref_rhs: Vec<Fraction>,
    },
    Underdetermined {
        rank: usize,
        pivot_columns: Vec<usize>,
        free_columns: Vec<usize>,
        particular_solution: Vec<Fraction>,
        rref_matrix: Vec<Vec<Fraction>>,
        rref_rhs: Vec<Fraction>,
    },
    Inconsistent {
        rank: usize,
        pivot_columns: Vec<usize>,
        rref_matrix: Vec<Vec<Fraction>>,
        rref_rhs: Vec<Fraction>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolveReport {
    pub classification: SystemSolution,
    pub work_used: usize,
}

fn charge_work(work: &mut usize, max_work: usize, units: usize) -> Result<(), LinearSystemError> {
    *work = work
        .checked_add(units)
        .filter(|total| *total <= max_work)
        .ok_or_else(|| {
            LinearSystemError::LimitExceeded(format!("work limit {max_work} exceeded"))
        })?;
    Ok(())
}

fn zero_frac(limits: FractionLimits) -> Result<Fraction, LinearSystemError> {
    Fraction::new(0, 1, limits).map_err(LinearSystemError::CoefficientGrowth)
}

fn is_zero(f: Fraction) -> bool {
    f.parts().0 == 0
}

/// Solves `matrix * x = rhs` over exact [`Fraction`] values using deterministic Gauss–Jordan RREF.
pub fn solve_rational_system(
    matrix: &[Vec<Fraction>],
    rhs: &[Fraction],
    limits: LinearSystemLimits,
) -> Result<SolveReport, LinearSystemError> {
    if matrix.is_empty() || matrix[0].is_empty() {
        return Err(LinearSystemError::ZeroDimensions);
    }
    let rows = matrix.len();
    let cols = matrix[0].len();
    if rows > limits.matrix.max_rows {
        return Err(LinearSystemError::LimitExceeded(format!(
            "row count {rows} exceeds limit {}",
            limits.matrix.max_rows
        )));
    }
    if cols > limits.matrix.max_columns {
        return Err(LinearSystemError::LimitExceeded(format!(
            "column count {cols} exceeds limit {}",
            limits.matrix.max_columns
        )));
    }
    let aug_elements = rows.checked_mul(cols + 1).ok_or_else(|| {
        LinearSystemError::LimitExceeded("augmented element count overflow".into())
    })?;
    if aug_elements > limits.matrix.max_elements {
        return Err(LinearSystemError::LimitExceeded(format!(
            "augmented element count {aug_elements} exceeds limit {}",
            limits.matrix.max_elements
        )));
    }
    if rhs.len() != rows {
        return Err(LinearSystemError::RhsLengthMismatch {
            rows,
            rhs_len: rhs.len(),
        });
    }

    let mut work = 0usize;
    let fl = limits.fraction;
    let zero = zero_frac(fl)?;

    // Validate rectangular shape and initial coefficient bounds.
    let mut a = Vec::with_capacity(rows);
    let mut b = Vec::with_capacity(rows);
    for (r_idx, row) in matrix.iter().enumerate() {
        if row.len() != cols {
            return Err(LinearSystemError::RaggedMatrix {
                row: r_idx + 1,
                expected: cols,
                actual: row.len(),
            });
        }
        let mut cloned_row = Vec::with_capacity(cols);
        for &cell in row {
            charge_work(&mut work, limits.max_work, 1)?;
            // Re-validate cell against limits.fraction.
            let (n, d) = cell.parts();
            cloned_row.push(Fraction::new(n, d, fl).map_err(LinearSystemError::CoefficientGrowth)?);
        }
        let (bn, bd) = rhs[r_idx].parts();
        b.push(Fraction::new(bn, bd, fl).map_err(LinearSystemError::CoefficientGrowth)?);
        a.push(cloned_row);
    }

    let mut pivot_row = 0usize;
    let mut pivot_columns = Vec::new();
    let mut free_columns = Vec::new();

    for col in 0..cols {
        if pivot_row >= rows {
            free_columns.push(col);
            continue;
        }
        let mut found_pivot = None;
        for (r, row_vals) in a.iter().enumerate().skip(pivot_row) {
            charge_work(&mut work, limits.max_work, 1)?;
            if !is_zero(row_vals[col]) {
                found_pivot = Some(r);
                break;
            }
        }

        let Some(p_row) = found_pivot else {
            free_columns.push(col);
            continue;
        };

        if p_row != pivot_row {
            a.swap(p_row, pivot_row);
            b.swap(p_row, pivot_row);
        }

        let pivot_val = a[pivot_row][col];
        for cell in a[pivot_row].iter_mut().take(cols).skip(col) {
            charge_work(&mut work, limits.max_work, 1)?;
            *cell = cell
                .div(pivot_val, fl)
                .map_err(LinearSystemError::CoefficientGrowth)?;
        }
        b[pivot_row] = b[pivot_row]
            .div(pivot_val, fl)
            .map_err(LinearSystemError::CoefficientGrowth)?;

        for r in 0..rows {
            if r == pivot_row {
                continue;
            }
            let factor = a[r][col];
            if is_zero(factor) {
                continue;
            }
            for j in col..cols {
                charge_work(&mut work, limits.max_work, 1)?;
                let prod = factor
                    .mul(a[pivot_row][j], fl)
                    .map_err(LinearSystemError::CoefficientGrowth)?;
                a[r][j] = a[r][j]
                    .sub(prod, fl)
                    .map_err(LinearSystemError::CoefficientGrowth)?;
            }
            let rhs_prod = factor
                .mul(b[pivot_row], fl)
                .map_err(LinearSystemError::CoefficientGrowth)?;
            b[r] = b[r]
                .sub(rhs_prod, fl)
                .map_err(LinearSystemError::CoefficientGrowth)?;
        }

        pivot_columns.push(col);
        pivot_row += 1;
    }

    let rank = pivot_columns.len();
    for &rhs_val in b.iter().skip(rank) {
        charge_work(&mut work, limits.max_work, 1)?;
        if !is_zero(rhs_val) {
            return Ok(SolveReport {
                classification: SystemSolution::Inconsistent {
                    rank,
                    pivot_columns,
                    rref_matrix: a,
                    rref_rhs: b,
                },
                work_used: work,
            });
        }
    }

    let mut solution = vec![zero; cols];
    for (row_idx, &pcol) in pivot_columns.iter().enumerate() {
        solution[pcol] = b[row_idx];
    }

    let classification = if rank == cols {
        SystemSolution::Unique {
            rank,
            solution,
            rref_matrix: a,
            rref_rhs: b,
        }
    } else {
        SystemSolution::Underdetermined {
            rank,
            pivot_columns,
            free_columns,
            particular_solution: solution,
            rref_matrix: a,
            rref_rhs: b,
        }
    };

    Ok(SolveReport {
        classification,
        work_used: work,
    })
}
