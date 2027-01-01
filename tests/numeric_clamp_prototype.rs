#![forbid(unsafe_code)]

mod decimal {
    pub use vilok::decimal::Decimal;
}

#[path = "../src/numeric_clamp_prototype.rs"]
mod numeric_clamp_prototype;

use decimal::Decimal;
use numeric_clamp_prototype::{ClampOutcome, IntervalError, NumericInterval, clamp_checked};

fn d(text: &str) -> Decimal {
    Decimal::parse(text).expect("valid decimal literal")
}

#[test]
fn accepts_in_range_values_and_endpoints_exactly() {
    let interval = NumericInterval::new(d("-10.5"), d("10.5")).unwrap();
    assert_eq!(interval.lower(), d("-10.50"));
    assert_eq!(interval.upper(), d("10.50"));

    for raw in [
        "-10.5",
        "-10.50",
        "-0.000000000000000001",
        "0",
        "3.25",
        "10.5",
    ] {
        let value = d(raw);
        assert!(interval.contains(value));
        assert_eq!(interval.clamp(value), value);
        assert_eq!(interval.clamp_outcome(value), ClampOutcome::InRange(value));
        assert_eq!(
            clamp_checked(value, d("-10.5"), d("10.5")).unwrap(),
            ClampOutcome::InRange(value)
        );
    }
}

#[test]
fn clamps_values_outside_bounds_with_full_decimal_precision() {
    let lower = d("1.000000000000000001");
    let upper = d("1.000000000000000005");
    let interval = NumericInterval::new(lower, upper).unwrap();

    let below = d("1.000000000000000000");
    assert!(!interval.contains(below));
    assert_eq!(
        interval.clamp_outcome(below),
        ClampOutcome::ClampedToLower(lower)
    );
    assert_eq!(interval.clamp(below), lower);

    let above = d("1.000000000000000006");
    assert!(!interval.contains(above));
    assert_eq!(
        interval.clamp_outcome(above),
        ClampOutcome::ClampedToUpper(upper)
    );
    assert_eq!(interval.clamp(above), upper);

    let neg_lower = d("-5.25");
    let neg_upper = d("-1.75");
    assert_eq!(
        clamp_checked(d("-9"), neg_lower, neg_upper).unwrap(),
        ClampOutcome::ClampedToLower(neg_lower)
    );
    assert_eq!(
        clamp_checked(d("0"), neg_lower, neg_upper).unwrap(),
        ClampOutcome::ClampedToUpper(neg_upper)
    );
}

#[test]
fn handles_equal_bounds_as_a_single_point_interval() {
    let point = d("2.50");
    let interval = NumericInterval::new(d("2.5"), point).unwrap();

    assert!(interval.contains(d("2.500")));
    assert_eq!(
        interval.clamp_outcome(d("2.5")),
        ClampOutcome::InRange(point)
    );
    assert_eq!(
        interval.clamp_outcome(d("2.499999999999999999")),
        ClampOutcome::ClampedToLower(point)
    );
    assert_eq!(
        interval.clamp_outcome(d("2.500000000000000001")),
        ClampOutcome::ClampedToUpper(point)
    );
}

#[test]
fn rejects_reversed_bounds_with_readable_message_and_never_swaps() {
    let pairs = [
        ("10", "5"),
        ("-1", "-5"),
        ("0.000000000000000002", "0.000000000000000001"),
    ];
    for (lo, hi) in pairs {
        let lower = d(lo);
        let upper = d(hi);
        let err = NumericInterval::new(lower, upper).unwrap_err();
        assert_eq!(err, IntervalError::ReversedBounds { lower, upper });

        // Even when the value lies between upper and lower, reversed bounds remain an error.
        assert_eq!(clamp_checked(upper, lower, upper).unwrap_err(), err);
        assert_eq!(clamp_checked(lower, lower, upper).unwrap_err(), err);

        let message = err.to_string();
        assert!(message.contains("Invalid interval"));
        assert!(message.contains(&lower.to_string()));
        assert!(message.contains(&upper.to_string()));
        assert!(message.contains("less than or equal"));
    }
}

#[test]
fn supports_extreme_decimal_bounds() {
    let min = d("-9223372036854775808");
    let max = d("9223372036854775807.999999999999999999");
    let interval = NumericInterval::new(min, max).unwrap();

    assert!(interval.contains(min));
    assert!(interval.contains(max));
    assert_eq!(interval.clamp(min), min);
    assert_eq!(interval.clamp(max), max);
    assert_eq!(
        NumericInterval::new(max, min).unwrap_err(),
        IntervalError::ReversedBounds {
            lower: max,
            upper: min
        }
    );
}
