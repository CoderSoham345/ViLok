#![forbid(unsafe_code)]

#[path = "../src/matrix_row_col_prototype.rs"]
mod matrix_row_col_prototype;

use matrix_row_col_prototype::{extract_column, extract_row, replace_column, replace_row};
use vilok::decimal::Decimal;
use vilok::matrix_prototype::{Matrix, MatrixLimits};

fn dec(n: i64) -> Decimal {
    Decimal::from(n)
}

fn sample_matrix() -> Matrix {
    Matrix::from_rows(
        &[vec![dec(1), dec(2), dec(3)], vec![dec(4), dec(5), dec(6)]],
        MatrixLimits::default(),
    )
    .unwrap()
}

#[test]
fn extract_row_and_column_return_owned_values_without_aliasing() {
    let mut m = sample_matrix();
    let mut r1 = extract_row(&m, 1).unwrap();
    let c2 = extract_column(&m, 2).unwrap();
    assert_eq!(r1, vec![dec(1), dec(2), dec(3)]);
    assert_eq!(c2, vec![dec(2), dec(5)]);

    r1[0] = dec(99);
    assert_eq!(m.get(1, 1).unwrap(), dec(1));

    replace_row(&mut m, 1, &[dec(10), dec(20), dec(30)]).unwrap();
    assert_eq!(c2, vec![dec(2), dec(5)]);
    assert_eq!(extract_row(&m, 1).unwrap(), vec![dec(10), dec(20), dec(30)]);
    assert_eq!(extract_row(&m, 2).unwrap(), vec![dec(4), dec(5), dec(6)]);
}

#[test]
fn replace_row_and_column_are_atomic_on_bounds_and_shape_errors() {
    let mut m = sample_matrix();
    let before = m.clone();

    assert!(extract_row(&m, 0).is_err());
    assert!(extract_row(&m, 3).is_err());
    assert!(extract_column(&m, 0).is_err());
    assert!(extract_column(&m, 4).is_err());

    assert!(replace_row(&mut m, 0, &[dec(1), dec(2), dec(3)]).is_err());
    assert!(replace_row(&mut m, 1, &[dec(1), dec(2)]).is_err());
    assert!(replace_column(&mut m, 4, &[dec(1), dec(2)]).is_err());
    assert!(replace_column(&mut m, 1, &[dec(1), dec(2), dec(3)]).is_err());
    assert_eq!(m, before);

    replace_column(&mut m, 3, &[dec(30), dec(60)]).unwrap();
    assert_eq!(extract_column(&m, 3).unwrap(), vec![dec(30), dec(60)]);
    assert_eq!(extract_column(&m, 1).unwrap(), vec![dec(1), dec(4)]);
    assert_eq!(extract_column(&m, 2).unwrap(), vec![dec(2), dec(5)]);
    assert_eq!(extract_row(&m, 1).unwrap(), vec![dec(1), dec(2), dec(30)]);
    assert_eq!(extract_row(&m, 2).unwrap(), vec![dec(4), dec(5), dec(60)]);
}
