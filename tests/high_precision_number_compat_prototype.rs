//! Deterministic compatibility tests for Issue #204:
//! High-precision exact `Number` compatibility prototype (`CompatSession`).

#![forbid(unsafe_code)]

#[path = "../src/high_precision_number_compat_prototype.rs"]
mod high_precision_number_compat_prototype;

use high_precision_number_compat_prototype::{CompatError, CompatSession, PrecisionBudget};
use vilok::{
    big_decimal_prototype::{self, Error as BigError, Limits},
    decimal::{self, DIVISION_SCALE, Decimal, DecimalError, MAX_SCALE},
};

fn dec(s: &str) -> Decimal {
    Decimal::parse(s).expect("valid Decimal literal")
}

#[test]
fn canonical_display_and_roundtrip_match_number_for_all_landmarks() {
    let mut session = CompatSession::new(PrecisionBudget::compat_number_baseline()).unwrap();
    let samples = [
        "0",
        "-0.000",
        "1",
        "1.0",
        "1.00",
        "0.1",
        "0.2",
        "0.3",
        "-1.005",
        "1.005",
        "9223372036854775807.999999999999999999",
        "-9223372036854775808",
        "0.000000000000000001",
        "-0.000000000000000001",
    ];

    for raw in samples {
        let d = dec(raw);
        let b = session.widen_number(d).unwrap();
        let display_b = session.canonical_display(&b).unwrap();
        assert_eq!(display_b, d.to_string(), "display mismatch for {raw}");
        let narrowed = session.narrow_to_number(&b).unwrap();
        assert_eq!(narrowed, d, "roundtrip mismatch for {raw}");
    }
}

#[test]
fn approved_number_operations_agree_bit_for_bit_with_decimal() {
    let mut session = CompatSession::new(PrecisionBudget::high_precision_default()).unwrap();
    let values = [
        "0",
        "0.1",
        "0.2",
        "0.5",
        "-0.5",
        "1.005",
        "-1.005",
        "2",
        "3",
        "-3",
        "7",
        "12345.6789",
        "-987.654321",
        "0.000000001",
    ];

    for &lhs_s in &values {
        for &rhs_s in &values {
            let dl = dec(lhs_s);
            let dr = dec(rhs_s);
            let bl = session.widen_number(dl).unwrap();
            let br = session.widen_number(dr).unwrap();

            // Comparison
            assert_eq!(session.compare(&bl, &br).unwrap(), dl.cmp(&dr));

            // Addition
            if let Ok(expected) = dl.checked_add(dr) {
                let got = session.add(&bl, &br).unwrap();
                assert_eq!(session.narrow_to_number(&got).unwrap(), expected);
                assert_eq!(
                    session.canonical_display(&got).unwrap(),
                    expected.to_string()
                );
            }

            // Subtraction
            if let Ok(expected) = dl.checked_sub(dr) {
                let got = session.sub(&bl, &br).unwrap();
                assert_eq!(session.narrow_to_number(&got).unwrap(), expected);
                assert_eq!(
                    session.canonical_display(&got).unwrap(),
                    expected.to_string()
                );
            }

            // Multiplication
            if let Ok(expected) = dl.checked_mul(dr) {
                let got = session.mul(&bl, &br).unwrap();
                assert_eq!(session.narrow_to_number(&got).unwrap(), expected);
                assert_eq!(
                    session.canonical_display(&got).unwrap(),
                    expected.to_string()
                );
            }

            // Default division (10 places, half away from zero)
            match dl.checked_div(dr) {
                Ok(expected) => {
                    let got = session.div_default(&bl, &br).unwrap();
                    assert_eq!(session.narrow_to_number(&got).unwrap(), expected);
                    assert_eq!(
                        session.canonical_display(&got).unwrap(),
                        expected.to_string()
                    );
                }
                Err(DecimalError::DivisionByZero) => {
                    assert_eq!(
                        session.div_default(&bl, &br),
                        Err(CompatError::Big(BigError::DivisionByZero))
                    );
                }
                Err(_) => {}
            }
        }
    }
}

#[test]
fn explicit_rounding_matches_decimal_ties_away_from_zero() {
    let mut session = CompatSession::new(PrecisionBudget::high_precision_default()).unwrap();
    let cases = [
        ("1.005", 2),
        ("-1.005", 2),
        ("2.5", 0),
        ("-2.5", 0),
        ("999.5", 0),
        ("-999.5", 0),
        ("0.00000000005", 10),
        ("-0.00000000005", 10),
        ("123.4567890123456789", 6),
        ("0", 0),
        ("0", 18),
    ];

    for (raw, places) in cases {
        let d = dec(raw);
        let b = session.widen_number(d).unwrap();
        let expected = d.round_to(places).unwrap();
        let got = session.round_to_places(&b, places as usize).unwrap();
        assert_eq!(
            session.narrow_to_number(&got).unwrap(),
            expected,
            "round({raw}, {places})"
        );
        assert_eq!(
            session.canonical_display(&got).unwrap(),
            expected.to_string()
        );
    }
}

#[test]
fn high_precision_exceeds_number_and_narrowing_never_truncates() {
    let mut session = CompatSession::new(PrecisionBudget::high_precision_default()).unwrap();

    // Exceeds Number's 2^63 upper bound
    let big_int = session.parse("9223372036854775808").unwrap();
    assert_eq!(
        session.narrow_to_number(&big_int),
        Err(CompatError::NarrowingFailed(DecimalError::LiteralTooLarge))
    );

    // Exceeds Number's 18-place scale bound
    let tiny = session.parse("0.0000000000000000001").unwrap();
    assert_eq!(
        session.narrow_to_number(&tiny),
        Err(CompatError::NarrowingFailed(
            DecimalError::TooManyFractionDigits
        ))
    );

    // High-precision division beyond 10 places succeeds explicitly and narrows cleanly if <= 18 places
    let one = session.parse("1").unwrap();
    let three = session.parse("3").unwrap();
    let q30 = session.div_to_places(&one, &three, 30).unwrap();
    assert_eq!(
        session.canonical_display(&q30).unwrap(),
        "0.333333333333333333333333333333"
    );
    assert_eq!(
        session.narrow_to_number(&q30),
        Err(CompatError::NarrowingFailed(
            DecimalError::TooManyFractionDigits
        ))
    );

    // Explicit rounding brings a 30-place value back into Number's 18-place domain
    let q18 = session
        .round_to_places(&q30, usize::from(MAX_SCALE))
        .unwrap();
    assert_eq!(
        session.narrow_to_number(&q18).unwrap(),
        dec("0.333333333333333333")
    );
}

#[test]
fn host_selected_precision_budgets_are_enforced_and_cumulative() {
    // Host selects a custom 20-place default division budget
    let custom_budget = PrecisionBudget::custom(
        Limits {
            digits: 64,
            places: 32,
            work: 500_000,
        },
        20,
        500_000,
    )
    .unwrap();
    let mut session = CompatSession::new(custom_budget).unwrap();
    let one = session.parse("1").unwrap();
    let three = session.parse("3").unwrap();
    let q20 = session.div_default(&one, &three).unwrap();
    assert_eq!(
        session.canonical_display(&q20).unwrap(),
        "0.33333333333333333333"
    );
    // Asking beyond host's 32-place limit fails cleanly
    assert_eq!(
        session.div_to_places(&one, &three, 33),
        Err(CompatError::Big(BigError::PrecisionLimit))
    );

    // Cumulative run work budget stops repeated operations before allocation
    let tight = PrecisionBudget::custom(
        Limits {
            digits: 64,
            places: 32,
            work: 10_000,
        },
        DIVISION_SCALE as usize,
        200,
    )
    .unwrap();
    let mut tight_session = CompatSession::new(tight).unwrap();
    let a = tight_session.parse("1234567890.1234567890").unwrap();
    let b = tight_session.parse("9876543210.9876543210").unwrap();
    assert_eq!(
        tight_session.mul(&a, &b),
        Err(CompatError::RunWorkBudgetExceeded)
    );
}

#[test]
fn invalid_host_budget_rejected_before_session_starts() {
    let bad = PrecisionBudget::custom(
        Limits {
            digits: 32,
            places: 8,
            work: 10_000,
        },
        10,
        10_000,
    );
    assert_eq!(bad, Err(CompatError::Big(BigError::PrecisionLimit)));
}

#[test]
fn session_reports_its_selected_budget_and_remaining_work() {
    let budget = PrecisionBudget::compat_number_baseline();
    let mut session = CompatSession::new(budget).unwrap();
    assert_eq!(session.budget(), budget);
    assert_eq!(session.work_used(), 0);
    assert_eq!(session.work_remaining(), budget.run_work_budget);
    session.parse("12.5").unwrap();
    assert_eq!(session.work_used(), 4);
    assert_eq!(session.work_remaining(), budget.run_work_budget - 4);
}
