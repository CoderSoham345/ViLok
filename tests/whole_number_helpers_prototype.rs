#![forbid(unsafe_code)]

#[path = "../src/whole_number_helpers_prototype.rs"]
mod whole_number_helpers_prototype;

use whole_number_helpers_prototype::{
    ExactNumber, MathErrorKind, MathLimits, gcd, is_divisible, is_even, is_odd, lcm, sign,
};

fn w(v: i128) -> ExactNumber {
    ExactNumber {
        unscaled: v,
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
            ExactNumber {
                unscaled: 1200,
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
fn validates_operands_before_lcm_zero_rule_and_checks_overflow() {
    let frac = ExactNumber {
        unscaled: 125,
        scale: 2,
    };
    let ef = gcd(frac, w(5), lim()).unwrap_err();
    assert_eq!(ef.kind, MathErrorKind::FractionalValue);
    assert!(!ef.is_uncatchable());
    let el_frac = lcm(w(0), frac, lim()).unwrap_err();
    assert_eq!(el_frac.kind, MathErrorKind::FractionalValue);
    let ez = is_divisible(w(10), w(0)).unwrap_err();
    assert_eq!(ez.kind, MathErrorKind::DivisionByZero);
    let eo_min = gcd(w(i128::MIN), w(1), lim()).unwrap_err();
    assert_eq!(eo_min.kind, MathErrorKind::ArithmeticOverflow);
    assert!(eo_min.is_uncatchable());
    let el_min = lcm(w(0), w(i128::MIN), lim()).unwrap_err();
    assert_eq!(el_min.kind, MathErrorKind::ArithmeticOverflow);
    let eo_lcm = lcm(w(i128::MAX), w(2), lim()).unwrap_err();
    assert_eq!(eo_lcm.kind, MathErrorKind::ArithmeticOverflow);
    let es = gcd(w(48), w(18), MathLimits { max_steps: 1 }).unwrap_err();
    assert_eq!(es.kind, MathErrorKind::StepLimitExceeded);
}

#[test]
fn shared_meter_can_stop_euclidean_work_before_the_next_division() {
    use whole_number_helpers_prototype::{MathError, gcd_metered, lcm_metered};
    let mut spent = 0;
    assert_eq!(
        gcd_metered(w(84), w(126), || {
            spent += 1;
            Ok(())
        })
        .unwrap(),
        42
    );
    assert_eq!(spent, 3);
    let err = lcm_metered(w(84), w(126), || {
        Err(MathError {
            kind: MathErrorKind::StepLimitExceeded,
            message: "shared limit".into(),
        })
    })
    .unwrap_err();
    assert_eq!(err.kind, MathErrorKind::StepLimitExceeded);
}
