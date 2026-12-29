#![forbid(unsafe_code)]

#[path = "../src/stdlib_conformance_prototype.rs"]
mod stdlib_conformance_prototype;

use stdlib_conformance_prototype::{
    ConformanceErrorKind, SharedBudget, check_unicode_nonempty, csv_roundtrip_row,
    exact_div_scaled, validate_date,
};

#[test]
fn covers_csv_unicode_exact_numbers_and_date_boundaries() {
    let mut b = SharedBudget::new(32, 64, 512);
    assert_eq!(
        csv_roundtrip_row(&["a", "b,c", "d\"e"], &mut b).unwrap(),
        "a,\"b,c\",\"d\"\"e\""
    );
    assert_eq!(check_unicode_nonempty("नमस्ते", &mut b).unwrap(), 6);
    assert_eq!(exact_div_scaled(1000, 4, &mut b).unwrap(), 250);
    assert_eq!(validate_date(2024, 2, 29, &mut b).unwrap(), (2024, 2, 29));
    assert_eq!(
        validate_date(2026, 2, 29, &mut b).unwrap_err().kind,
        ConformanceErrorKind::InvalidDate
    );
    assert_eq!(
        exact_div_scaled(1, 0, &mut b).unwrap_err().kind,
        ConformanceErrorKind::DivisionByZero
    );
}

#[test]
fn enforces_cumulative_shared_budget_and_overflow_atomically() {
    let mut b = SharedBudget::new(2, 16, 64);
    let _ = csv_roundtrip_row(&["x", "y"], &mut b).unwrap();
    let ei = csv_roundtrip_row(&["z"], &mut b).unwrap_err();
    assert_eq!(ei.kind, ConformanceErrorKind::ItemLimitExceeded);
    assert!(ei.is_uncatchable());
    let mut bs = SharedBudget::new(16, 1, 64);
    let _ = validate_date(2026, 12, 29, &mut bs).unwrap();
    let es = validate_date(2026, 12, 30, &mut bs).unwrap_err();
    assert_eq!(es.kind, ConformanceErrorKind::StepLimitExceeded);
    assert!(es.is_uncatchable());
    let mut ba = SharedBudget::new(16, 16, 4);
    let ea = check_unicode_nonempty("hello", &mut ba).unwrap_err();
    assert_eq!(ea.kind, ConformanceErrorKind::AllocLimitExceeded);
    assert!(ea.is_uncatchable());
    let mut bo = SharedBudget::new(16, 16, 64);
    let eo = exact_div_scaled(i128::MIN, -1, &mut bo).unwrap_err();
    assert_eq!(eo.kind, ConformanceErrorKind::Overflow);
    assert!(eo.is_uncatchable());
}
