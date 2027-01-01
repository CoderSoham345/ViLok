#![forbid(unsafe_code)]

#[path = "../src/stats_prototype.rs"]
mod stats_prototype;

use stats_prototype::{
    Decimal, StatsErrorKind, StatsLimits, interquartile_range, median, mode, percentile, quantile,
    quartiles, range,
};

fn d(unscaled: i128, scale: u32) -> Decimal {
    Decimal { unscaled, scale }
}
fn lim() -> StatsLimits {
    StatsLimits {
        max_items: 128,
        max_steps: 2048,
    }
}

#[test]
fn median_odd_even_and_negatives_match_hand_calculation() {
    assert_eq!(
        median(&[d(30, 0), d(10, 0), d(20, 0)], lim()).unwrap(),
        d(20, 0)
    );
    assert_eq!(
        median(&[d(1, 0), d(2, 0), d(3, 0), d(4, 0)], lim()).unwrap(),
        d(25, 1)
    );
    assert_eq!(
        median(&[d(-10, 0), d(-2, 0), d(-6, 0), d(-4, 0)], lim()).unwrap(),
        d(-5, 0)
    );
}

#[test]
fn mode_handles_single_multiple_and_normalized_duplicates() {
    assert_eq!(
        mode(&[d(10, 1), d(100, 2), d(2, 0), d(2, 0), d(3, 0)], lim()).unwrap(),
        vec![d(1, 0), d(2, 0)]
    );
    assert_eq!(
        mode(&[d(5, 0), d(1, 0), d(3, 0)], lim()).unwrap(),
        vec![d(1, 0), d(3, 0), d(5, 0)]
    );
}

#[test]
fn range_and_percentile_match_hand_calculation() {
    let xs = [d(10, 0), d(20, 0), d(30, 0), d(40, 0), d(50, 0)];
    assert_eq!(range(&xs, lim()).unwrap(), d(40, 0));
    assert_eq!(percentile(&xs, 0, lim()).unwrap(), d(10, 0));
    assert_eq!(percentile(&xs, 90, lim()).unwrap(), d(50, 0));
    assert_eq!(percentile(&xs, 50, lim()).unwrap(), d(30, 0));
    assert_eq!(
        percentile(&xs, 101, lim()).unwrap_err().kind,
        StatsErrorKind::InvalidPercentile
    );
}

#[test]
fn enforces_empty_input_overflow_and_host_limits_atomically() {
    assert_eq!(
        median(&[], lim()).unwrap_err().kind,
        StatsErrorKind::EmptyInput
    );
    let ov = range(&[d(i128::MIN, 0), d(i128::MAX, 0)], lim()).unwrap_err();
    assert_eq!(ov.kind, StatsErrorKind::ArithmeticOverflow);
    assert!(ov.is_uncatchable());
    let li = median(
        &[d(1, 0), d(2, 0), d(3, 0)],
        StatsLimits {
            max_items: 2,
            max_steps: 100,
        },
    )
    .unwrap_err();
    assert_eq!(li.kind, StatsErrorKind::ItemLimitExceeded);
    assert!(li.is_uncatchable());
    let ls = median(
        &[d(3, 0), d(2, 0), d(1, 0)],
        StatsLimits {
            max_items: 10,
            max_steps: 1,
        },
    )
    .unwrap_err();
    assert_eq!(ls.kind, StatsErrorKind::StepLimitExceeded);
    assert!(ls.is_uncatchable());
}

#[test]
fn quantile_endpoints_and_quartiles_match_hand_calculation() {
    // Type-7 rule: h = (n - 1) * p / 100 over the sorted sample.
    let xs = [d(10, 0), d(20, 0), d(30, 0), d(40, 0), d(50, 0)];
    assert_eq!(quantile(&xs, 0, lim()).unwrap(), d(10, 0));
    assert_eq!(quantile(&xs, 25, lim()).unwrap(), d(20, 0));
    assert_eq!(quantile(&xs, 50, lim()).unwrap(), d(30, 0));
    assert_eq!(quantile(&xs, 75, lim()).unwrap(), d(40, 0));
    assert_eq!(quantile(&xs, 100, lim()).unwrap(), d(50, 0));
    assert_eq!(interquartile_range(&xs, lim()).unwrap(), d(20, 0));

    // [1, 2, 3, 4]: q1 at h = 0.75 is 1.75, median 2.5, q3 at
    // h = 2.25 is 3.25, so the IQR is exactly 1.5.
    let q = quartiles(&[d(1, 0), d(2, 0), d(3, 0), d(4, 0)], lim()).unwrap();
    assert_eq!(q.first, d(175, 2));
    assert_eq!(q.median, d(25, 1));
    assert_eq!(q.third, d(325, 2));
    assert_eq!(q.interquartile_range, d(15, 1));
}

#[test]
fn quantile_sorts_a_copy_and_handles_duplicates_and_negatives() {
    let mut xs = [d(40, 0), d(10, 0), d(30, 0), d(20, 0)];
    let q = quartiles(&xs, lim()).unwrap();
    assert_eq!(q.first, d(175, 1));
    assert_eq!(q.median, d(25, 0));
    assert_eq!(q.third, d(325, 1));
    assert_eq!(q.interquartile_range, d(15, 0));
    // The caller's order is untouched.
    assert_eq!(xs, [d(40, 0), d(10, 0), d(30, 0), d(20, 0)]);
    xs.reverse();
    assert_eq!(quartiles(&xs, lim()).unwrap(), q);

    // Duplicates: [2, 2, 2, 5] has q1 = median = 2 and
    // q3 = 2 + 0.25 * 3 = 2.75, so the IQR is 0.75.
    let dup = quartiles(&[d(2, 0), d(5, 0), d(2, 0), d(2, 0)], lim()).unwrap();
    assert_eq!(dup.first, d(2, 0));
    assert_eq!(dup.median, d(2, 0));
    assert_eq!(dup.third, d(275, 2));
    assert_eq!(dup.interquartile_range, d(75, 2));

    // Negatives: [-4, -1, 2] has q1 = -2.5, median = -1, q3 = 0.5.
    let neg = quartiles(&[d(2, 0), d(-4, 0), d(-1, 0)], lim()).unwrap();
    assert_eq!(neg.first, d(-25, 1));
    assert_eq!(neg.median, d(-1, 0));
    assert_eq!(neg.third, d(5, 1));
    assert_eq!(neg.interquartile_range, d(3, 0));
}

#[test]
fn quantile_is_exact_for_mixed_scales_and_agrees_with_median() {
    // [1.5, 2.25]: p25 = 1.5 + 0.25 * 0.75 = 1.6875 exactly,
    // p50 = 1.875 exactly. No rounding is involved.
    let xs = [d(15, 1), d(225, 2)];
    assert_eq!(quantile(&xs, 25, lim()).unwrap(), d(16875, 4));
    assert_eq!(quantile(&xs, 50, lim()).unwrap(), d(1875, 3));
    assert_eq!(
        quantile(&xs, 50, lim()).unwrap(),
        median(&xs, lim()).unwrap()
    );

    let odd = [d(3, 0), d(1, 0), d(2, 0)];
    assert_eq!(
        quantile(&odd, 50, lim()).unwrap(),
        median(&odd, lim()).unwrap()
    );
    let even = [d(4, 0), d(1, 0), d(3, 0), d(2, 0)];
    assert_eq!(
        quantile(&even, 50, lim()).unwrap(),
        median(&even, lim()).unwrap()
    );
}

#[test]
fn quantile_singleton_empty_invalid_and_limits() {
    let one = [d(75, 1)];
    for p in [0, 25, 50, 75, 100] {
        assert_eq!(quantile(&one, p, lim()).unwrap(), d(75, 1));
    }
    assert_eq!(interquartile_range(&one, lim()).unwrap(), d(0, 0));

    assert_eq!(
        quantile(&[], 50, lim()).unwrap_err().kind,
        StatsErrorKind::EmptyInput
    );
    assert_eq!(
        quartiles(&[], lim()).unwrap_err().kind,
        StatsErrorKind::EmptyInput
    );
    assert_eq!(
        quantile(&one, 101, lim()).unwrap_err().kind,
        StatsErrorKind::InvalidPercentile
    );

    let li = quartiles(
        &[d(1, 0), d(2, 0), d(3, 0)],
        StatsLimits {
            max_items: 2,
            max_steps: 100,
        },
    )
    .unwrap_err();
    assert_eq!(li.kind, StatsErrorKind::ItemLimitExceeded);
    assert!(li.is_uncatchable());

    let ls = quantile(
        &[d(3, 0), d(2, 0), d(1, 0)],
        75,
        StatsLimits {
            max_items: 10,
            max_steps: 1,
        },
    )
    .unwrap_err();
    assert_eq!(ls.kind, StatsErrorKind::StepLimitExceeded);
    assert!(ls.is_uncatchable());
}

#[test]
fn quantile_overflow_fails_atomically() {
    // Interpolating halfway to i128::MAX needs a checked wide
    // intermediate that does not fit, so it must fail, not wrap.
    let ov = quantile(&[d(0, 0), d(i128::MAX, 0)], 50, lim()).unwrap_err();
    assert_eq!(ov.kind, StatsErrorKind::ArithmeticOverflow);
    assert!(ov.is_uncatchable());
    // The endpoints themselves stay exact and reachable.
    assert_eq!(
        quantile(&[d(0, 0), d(i128::MAX, 0)], 100, lim()).unwrap(),
        d(i128::MAX, 0)
    );
    assert_eq!(
        quantile(&[d(0, 0), d(i128::MAX, 0)], 0, lim()).unwrap(),
        d(0, 0)
    );
}
