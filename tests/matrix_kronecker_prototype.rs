#![forbid(unsafe_code)]

#[path = "../src/matrix_kronecker_prototype.rs"]
mod matrix_kronecker_prototype;

use matrix_kronecker_prototype::{kronecker, kronecker_shape};
use vilok::decimal::{Decimal, DecimalError};
use vilok::matrix_prototype::{Matrix, MatrixLimits};

const WORK: usize = 1_000;

fn matrix(rows: &[&[&str]]) -> Matrix {
    let rows: Vec<Vec<Decimal>> = rows
        .iter()
        .map(|row| row.iter().map(|n| Decimal::parse(n).unwrap()).collect())
        .collect();
    Matrix::from_rows(&rows, MatrixLimits::default()).unwrap()
}

fn product(left: &Matrix, right: &Matrix) -> Matrix {
    kronecker(left, right, MatrixLimits::default(), WORK).unwrap()
}

fn limits(max_rows: usize, max_columns: usize, max_elements: usize) -> MatrixLimits {
    MatrixLimits {
        max_rows,
        max_columns,
        max_elements,
    }
}

#[test]
fn hand_checked_example_is_row_major() {
    let left = matrix(&[&["1", "2"], &["3", "4"]]);
    let right = matrix(&[&["0", "5"], &["6", "7"]]);
    assert_eq!(
        product(&left, &right).render(),
        "0, 5, 0, 10 | 6, 7, 12, 14 | 0, 15, 0, 20 | 18, 21, 24, 28"
    );
}

#[test]
fn identity_on_either_side_places_or_spreads_the_other_matrix() {
    let one = matrix(&[&["1"]]);
    let identity = matrix(&[&["1", "0"], &["0", "1"]]);
    let m = matrix(&[&["2", "3"], &["4", "5"]]);
    assert_eq!(product(&one, &m), m);
    assert_eq!(product(&m, &one), m);
    assert_eq!(
        product(&identity, &m).render(),
        "2, 3, 0, 0 | 4, 5, 0, 0 | 0, 0, 2, 3 | 0, 0, 4, 5"
    );
    assert_eq!(
        product(&m, &identity).render(),
        "2, 0, 3, 0 | 0, 2, 0, 3 | 4, 0, 5, 0 | 0, 4, 0, 5"
    );
}

#[test]
fn rectangular_inputs_multiply_rows_and_columns_separately() {
    let left = matrix(&[&["1", "2", "3"]]);
    let right = matrix(&[&["1", "10"], &["2", "20"], &["3", "30"], &["4", "40"]]);
    let result = product(&left, &right);
    assert_eq!((result.rows(), result.columns()), (4, 6));
    assert_eq!(
        result.render(),
        "1, 10, 2, 20, 3, 30 | 2, 20, 4, 40, 6, 60 | 3, 30, 6, 60, 9, 90 | 4, 40, 8, 80, 12, 120"
    );
}

#[test]
fn zeros_negatives_and_fractions_stay_exact() {
    let zeros = matrix(&[&["0", "0"]]);
    let left = matrix(&[&["-1.5", "0"], &["0.1", "-2"]]);
    let right = matrix(&[&["0.2", "-4"]]);
    assert_eq!(product(&zeros, &right).render(), "0, 0, 0, 0");
    assert_eq!(
        product(&left, &right).render(),
        "-0.3, 6, 0, 0 | 0.02, -0.4, -0.4, 8"
    );
}

#[test]
fn each_limit_accepts_the_exact_size_and_rejects_one_less() {
    // 2x1 and 2x3 give 4 rows, 3 columns, 12 cells and 12 multiplications.
    let left = matrix(&[&["1"], &["2"]]);
    let right = matrix(&[&["1", "2", "3"], &["4", "5", "6"]]);
    assert!(kronecker(&left, &right, limits(4, 3, 12), 12).is_ok());
    for (output, work, message) in [
        (limits(3, 3, 12), 12, "row count 4 exceeds limit 3"),
        (limits(4, 2, 12), 12, "column count 3 exceeds limit 2"),
        (limits(4, 3, 11), 12, "cell count 12 exceeds limit 11"),
        (
            limits(4, 3, 12),
            11,
            "needs 12 multiplication(s), exceeding work limit 11",
        ),
    ] {
        assert_eq!(
            kronecker(&left, &right, output, work),
            Err(format!("Kronecker product {message}"))
        );
    }
}

#[test]
fn zero_dimensions_are_rejected_before_overflow_and_limits() {
    // 2 * usize::MAX overflows and every limit is too small, so the zero check must run first.
    let huge = (usize::MAX, usize::MAX);
    for (left, right, message) in [
        ((0, 2), huge, "left matrix must have at least one row"),
        ((2, 0), huge, "left matrix must have at least one column"),
        (huge, (0, 2), "right matrix must have at least one row"),
        (huge, (2, 0), "right matrix must have at least one column"),
    ] {
        assert_eq!(
            kronecker_shape(left, right, limits(1, 1, 1), 0),
            Err(format!("Kronecker product {message}"))
        );
    }
}

#[test]
fn size_overflow_is_reported_before_any_limit() {
    // Real matrices this large would not fit in memory, so only shapes are used.
    for (left, right, name) in [
        ((usize::MAX, 1), (2, 1), "row"),
        ((1, usize::MAX), (1, 2), "column"),
        ((usize::MAX, 1), (1, 2), "cell"),
    ] {
        assert_eq!(
            kronecker_shape(left, right, limits(1, 1, 1), 0),
            Err(format!("Kronecker product {name} count overflow"))
        );
    }
}

#[test]
fn output_limits_are_reported_before_the_work_limit() {
    assert_eq!(
        kronecker_shape((2, 1), (2, 3), limits(3, 3, 12), 0),
        Err("Kronecker product row count 4 exceeds limit 3".to_string())
    );
}

#[cfg(target_pointer_width = "64")]
#[test]
fn work_limit_is_checked_before_the_result_is_allocated() {
    // The result would need about 35 TB, so reserving it first would fail differently.
    let big = Matrix::filled(1_024, 1_024, Decimal::ZERO, MatrixLimits::default()).unwrap();
    let unlimited = limits(usize::MAX, usize::MAX, usize::MAX);
    assert_eq!(
        kronecker(&big, &big, unlimited, WORK),
        Err(
            "Kronecker product needs 1099511627776 multiplication(s), exceeding work limit 1000"
                .to_string()
        )
    );
}

#[test]
fn number_errors_name_the_cell_and_leave_inputs_unchanged() {
    // Row 1 multiplies by 1 and succeeds; only the last cell, row 2 column 2, fails.
    for (last, factor, error) in [
        ("9223372036854775807", "2", DecimalError::ResultTooLarge),
        ("-9223372036854775808", "2", DecimalError::ResultTooSmall),
        (
            "0.0000000001",
            "0.0000000001",
            DecimalError::ResultNeedsTooManyPlaces,
        ),
    ] {
        let left = matrix(&[&["1", last]]);
        let right = matrix(&[&["1"], &[factor]]);
        let (left_before, right_before) = (left.clone(), right.clone());
        assert_eq!(
            kronecker(&left, &right, MatrixLimits::default(), WORK),
            Err(format!("Kronecker product row 2, column 2: {error}"))
        );
        assert_eq!((left, right), (left_before, right_before));
    }
}
