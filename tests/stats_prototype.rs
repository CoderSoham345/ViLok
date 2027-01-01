#![forbid(unsafe_code)]

#[path = "../src/stats_prototype.rs"]
mod stats_prototype;

use stats_prototype::{
    Decimal, MAX_SCALE, StatsErrorKind, StatsLimits, interquartile_range, median, mode, percentile,
    quantile, quartiles, range,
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

#[test]
fn quantile_near_maximum_scale_rounds_once_at_the_boundary() {
    assert_eq!(MAX_SCALE, 18);

    // Neighbour scale 16: the exact result needs scale 18, which an
    // ordinary Number can still store, so nothing is rounded.
    // [0.0000000000000001, 0.0000000000000002] at p25 is exactly
    // 0.000000000000000125.
    let s16 = [d(1, 16), d(2, 16)];
    assert_eq!(quantile(&s16, 25, lim()).unwrap(), d(125, 18));
    assert_eq!(quantile(&s16, 50, lim()).unwrap(), d(15, 17));

    // Neighbour scale 17: the exact result needs scale 19, so the one
    // final rounding drops one place, ties away from zero.
    // [1e-17, 2e-17] at p25 is exactly 12.5e-18, a tie, so 13e-18.
    let s17 = [d(1, 17), d(2, 17)];
    assert_eq!(quantile(&s17, 25, lim()).unwrap(), d(13, 18));
    // Below and above the tie: [0, 1e-17] at p24/p26 is 2.4e-18/2.6e-18.
    let s17_zero = [d(0, 0), d(1, 17)];
    assert_eq!(quantile(&s17_zero, 24, lim()).unwrap(), d(2, 18));
    assert_eq!(quantile(&s17_zero, 26, lim()).unwrap(), d(3, 18));
    // Negative tie rounds away from zero, not toward it:
    // [-2e-17, -1e-17] at p75 is exactly -12.5e-18, so -13e-18.
    let s17_neg = [d(-2, 17), d(-1, 17)];
    assert_eq!(quantile(&s17_neg, 75, lim()).unwrap(), d(-13, 18));

    // Neighbour scale 18 (the supported maximum): the exact result
    // needs scale 20, so the final rounding drops two places.
    // [0, 1e-18] at p49/p50/p51 is 0.49e-18/0.5e-18/0.51e-18.
    let s18 = [d(0, 0), d(1, 18)];
    assert_eq!(quantile(&s18, 49, lim()).unwrap(), d(0, 0));
    assert_eq!(quantile(&s18, 50, lim()).unwrap(), d(1, 18));
    assert_eq!(quantile(&s18, 51, lim()).unwrap(), d(1, 18));
    // The negative mirror image: [-1e-18, 0] at p50 is -0.5e-18, a tie
    // away from zero; at p51 it is -0.49e-18 and rounds to zero.
    let s18_neg = [d(-1, 18), d(0, 0)];
    assert_eq!(quantile(&s18_neg, 50, lim()).unwrap(), d(-1, 18));
    assert_eq!(quantile(&s18_neg, 51, lim()).unwrap(), d(0, 0));

    // Endpoints at the maximum scale stay exact sample elements and
    // are never rounded, however large the coefficient.
    let wide = [
        d(123_456_789_012_345_678, 18),
        d(123_456_789_012_345_679, 18),
    ];
    assert_eq!(quantile(&wide, 0, lim()).unwrap(), wide[0]);
    assert_eq!(quantile(&wide, 100, lim()).unwrap(), wide[1]);
    // Halfway between them is exactly ...678.5e-18, a tie at scale 18.
    assert_eq!(
        quantile(&wide, 50, lim()).unwrap(),
        d(123_456_789_012_345_679, 18)
    );
}

#[test]
fn quantile_rejects_scales_above_the_supported_maximum() {
    // Boundary regression: scale 19 does not normalize down, so it is
    // beyond what an ordinary Number can store and must be rejected
    // instead of producing a scale-21 result.
    let too_fine = [d(1, 19), d(2, 19)];
    let err = quantile(&too_fine, 50, lim()).unwrap_err();
    assert_eq!(err.kind, StatsErrorKind::UnsupportedScale);
    assert!(!err.is_uncatchable());
    assert_eq!(
        quartiles(&too_fine, lim()).unwrap_err().kind,
        StatsErrorKind::UnsupportedScale
    );
    assert_eq!(
        interquartile_range(&too_fine, lim()).unwrap_err().kind,
        StatsErrorKind::UnsupportedScale
    );

    // An extreme scale is rejected by the checked comparison, with no
    // wrapping `scale + 2` and no panic, even at an endpoint.
    let extreme = [d(1, u32::MAX)];
    assert_eq!(
        quantile(&extreme, 0, lim()).unwrap_err().kind,
        StatsErrorKind::UnsupportedScale
    );

    // Zero normalizes to scale 0 at any stated scale, without
    // spinning once per unit of an extreme scale.
    assert_eq!(quantile(&[d(0, u32::MAX)], 50, lim()).unwrap(), d(0, 0));

    // Trailing zeros do not count against the limit: 10 at scale 19
    // is 1 at scale 18, exactly at the supported maximum.
    assert_eq!(quantile(&[d(10, 19)], 50, lim()).unwrap(), d(1, 18));
    // And a genuine scale-18 singleton is accepted unchanged.
    assert_eq!(quantile(&[d(1, 18)], 50, lim()).unwrap(), d(1, 18));
}

#[test]
fn quantile_item_limit_precedes_unsupported_scale_scan() {
    // Regression: an oversized input must hit the item limit before
    // the sample is scanned for unsupported scales, so the uncatchable
    // work-limit error wins over the catchable data error even when
    // the sample also contains a scale beyond the supported maximum.
    let oversized = [d(1, 0), d(2, 0), d(1, 19)];
    let limits = StatsLimits {
        max_items: 2,
        max_steps: 100,
    };
    let err = quantile(&oversized, 50, limits).unwrap_err();
    assert_eq!(err.kind, StatsErrorKind::ItemLimitExceeded);
    assert!(err.is_uncatchable());
    assert_eq!(
        quartiles(&oversized, limits).unwrap_err().kind,
        StatsErrorKind::ItemLimitExceeded
    );
    assert_eq!(
        interquartile_range(&oversized, limits).unwrap_err().kind,
        StatsErrorKind::ItemLimitExceeded
    );

    // The same unsupported scale within the item limit is still the
    // catchable data error, so the ordering only changes which error
    // an oversized input returns.
    let within_limit = [d(1, 0), d(1, 19)];
    assert_eq!(
        quantile(&within_limit, 50, limits).unwrap_err().kind,
        StatsErrorKind::UnsupportedScale
    );
}

#[test]
fn interquartile_range_rounds_once_from_unrounded_quartiles() {
    // [0, 3e-18]: q1 is exactly 0.75e-18 (rounds to 1e-18), the median
    // is exactly 1.5e-18 (tie, rounds to 2e-18) and q3 is exactly
    // 2.25e-18 (rounds to 2e-18). The exact IQR is 1.5e-18, which
    // rounds once to 2e-18 -- one unit in the last place more than
    // subtracting the rounded quartiles (2e-18 - 1e-18) would give.
    // That difference is the point: the IQR must not accumulate the
    // two quartile rounding errors.
    let q = quartiles(&[d(0, 0), d(3, 18)], lim()).unwrap();
    assert_eq!(q.first, d(1, 18));
    assert_eq!(q.median, d(2, 18));
    assert_eq!(q.third, d(2, 18));
    assert_eq!(q.interquartile_range, d(2, 18));
    assert_eq!(
        interquartile_range(&[d(0, 0), d(3, 18)], lim()).unwrap(),
        d(2, 18)
    );

    // At neighbour scale 16 the quartiles and IQR are all exact at
    // scale 18, so the IQR also equals third - first exactly:
    // [1e-16, 2e-16] has q1 = 125e-18, q3 = 175e-18, IQR = 50e-18.
    let exact = quartiles(&[d(1, 16), d(2, 16)], lim()).unwrap();
    assert_eq!(exact.first, d(125, 18));
    assert_eq!(exact.third, d(175, 18));
    assert_eq!(exact.interquartile_range, d(5, 17));
}
