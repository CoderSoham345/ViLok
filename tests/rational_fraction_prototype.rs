#![forbid(unsafe_code)]
#[path = "../src/rational_fraction_prototype.rs"]
mod rational_fraction_prototype;
use rational_fraction_prototype::{Error, Fraction, Limits};
fn lim() -> Limits {
    Limits {
        magnitude: u64::MAX,
        places: 18,
    }
}
fn f(n: i64, d: i64) -> Fraction {
    Fraction::new(n, d, lim()).unwrap()
}
#[test]
fn canonical() {
    assert_eq!(f(-4, -6), f(2, 3));
    assert_eq!(f(4, -6).parts(), (-2, 3));
    assert_eq!(f(0, i64::MIN).parts(), (0, 1));
    assert!(f(-5, 7) < f(-2, 3));
    assert_eq!(f(i64::MIN, i64::MIN), f(1, 1));
    assert_eq!(Fraction::new(1, i64::MIN, lim()), Err(Error::Range));
    assert_eq!(Fraction::new(1, 0, lim()), Err(Error::ZeroDenominator));
}
#[test]
fn exact_arithmetic() {
    assert_eq!(f(1, 3).add(f(1, 6), lim()), Ok(f(1, 2)));
    assert_eq!(f(1, 3).sub(f(1, 2), lim()), Ok(f(-1, 6)));
    let a = f(i64::MAX, 2);
    let b = f(2, i64::MAX);
    assert_eq!(a.mul(b, lim()), Ok(f(1, 1)));
    assert_eq!(a.div(a, lim()), Ok(f(1, 1)));
    assert_eq!(f(1, 2).div(f(0, 1), lim()), Err(Error::ZeroDenominator));
    assert_eq!(f(i64::MAX, 1).add(f(1, 1), lim()), Err(Error::Range));
    assert_eq!(f(i64::MIN, 1).div(f(-1, 1), lim()), Err(Error::Range));
}
#[test]
fn one_round_at_requested_precision() {
    for (n, d, p, expect) in [
        (2, 3, 12, "0.666666666667"),
        (-1, 8, 2, "-0.13"),
        (1, 8, 2, "0.13"),
        (-1, 2, 0, "-1"),
        (-1, 100, 0, "0"),
        (2, 1, 18, "2"),
        (199, 200, 2, "1"),
    ] {
        assert_eq!(f(n, d).number(p, lim()).unwrap().to_string(), expect)
    }
}
#[test]
fn lower_host_limits() {
    let l = Limits {
        magnitude: 5,
        places: 2,
    };
    assert_eq!(Fraction::new(40, 20, l).unwrap(), f(2, 1));
    assert_eq!(Fraction::new(1, 6, l), Err(Error::Limit));
    assert_eq!(f(1, 6).sub(f(1, 6), l), Err(Error::Limit));
    assert_eq!(f(3, 1).mul(f(2, 1), l), Err(Error::Limit));
    assert_eq!(f(1, 3).number(3, l), Err(Error::Limit));
    assert_eq!(f(1, 3).number(19, lim()), Err(Error::Limit));
}
