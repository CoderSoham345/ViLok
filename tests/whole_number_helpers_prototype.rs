#![forbid(unsafe_code)]

#[path = "../src/whole_number_helpers_prototype.rs"]
mod whole_number_helpers_prototype;

use whole_number_helpers_prototype::{
    DecimalValue, MathErrorKind, MathLimits, gcd, is_divisible, is_even, is_odd, lcm, sign,
};

fn w(v: i128) -> DecimalValue {
    DecimalValue {
        scaled: v,
        scale: 0,
    }
}
fn lim() -> MathLimits {
    MathLimits { max_steps: 64 }
}

#[test]
fn computes_whole_number_helpers_across_zero_and_negatives() {
    assert_eq!(gcd(w(0), w(0), lim()).unwrap(), 0);
    assert_eq!(gcd(w(-12), w(18), lim()).unwrap(), 6);
    assert_eq!(lcm(w(0), w(5), lim()).unwrap(), 0);
    assert_eq!(lcm(w(-4), w(6), lim()).unwrap(), 12);
    assert_eq!(
        gcd(
            DecimalValue {
                scaled: 1200,
                scale: 2
            },
            w(8),
            lim()
        )
        .unwrap(),
        4
    );
    assert_eq!(sign(w(-9)).unwrap(), -1);
    assert_eq!(sign(w(0)).unwrap(), 0);
    assert_eq!(sign(w(9)).unwrap(), 1);
    assert!(is_divisible(w(-18), w(6)).unwrap());
    assert!(!is_divisible(w(19), w(6)).unwrap());
    assert!(is_even(w(0)).unwrap());
    assert!(is_even(w(-4)).unwrap());
    assert!(is_odd(w(-5)).unwrap());
}

#[test]
fn rejects_fractional_zero_divisor_overflow_and_step_limit() {
    let frac = DecimalValue {
        scaled: 125,
        scale: 2,
    };
    let ef = gcd(frac, w(5), lim()).unwrap_err();
    assert_eq!(ef.kind, MathErrorKind::FractionalOperand);
    assert!(!ef.is_uncatchable());
    let ez = is_divisible(w(10), w(0)).unwrap_err();
    assert_eq!(ez.kind, MathErrorKind::DivisionByZero);
    assert!(!ez.is_uncatchable());
    let eo_min = gcd(w(i128::MIN), w(1), lim()).unwrap_err();
    assert_eq!(eo_min.kind, MathErrorKind::Overflow);
    assert!(eo_min.is_uncatchable());
    let eo_lcm = lcm(w(i128::MAX), w(2), lim()).unwrap_err();
    assert_eq!(eo_lcm.kind, MathErrorKind::Overflow);
    assert!(eo_lcm.is_uncatchable());
    let es = gcd(w(48), w(18), MathLimits { max_steps: 1 }).unwrap_err();
    assert_eq!(es.kind, MathErrorKind::StepLimitExceeded);
    assert!(es.is_uncatchable());
}
