#![forbid(unsafe_code)]

#[path = "../src/histogram_prototype.rs"]
mod histogram_prototype;
// Only its histogram is used here, to check that both proposals agree.
#[allow(dead_code)]
#[path = "../src/statistics_surface_prototype.rs"]
mod statistics_surface_prototype;

use histogram_prototype::{Histogram, HistogramError, HistogramLimits, histogram, steps_needed};
use vilok::{
    decimal::Decimal,
    list::{DEFAULT_MAX_LIST_ELEMENTS, DEFAULT_MAX_RUN_ITERATIONS},
};

fn dec(text: &str) -> Decimal {
    Decimal::parse(text).expect("valid decimal fixture")
}

/// Numbers written with spaces between them, in the order given.
fn decs(text: &str) -> Vec<Decimal> {
    text.split_whitespace().map(dec).collect()
}

fn run(values: &str, boundaries: &str) -> Result<Histogram, HistogramError> {
    histogram(&decs(values), &decs(boundaries), HistogramLimits::default())
}

fn expected(below: usize, counts: &[usize], above: usize) -> Histogram {
    Histogram {
        below,
        counts: counts.to_vec(),
        above,
    }
}

#[test]
fn counts_a_hand_worked_example() {
    // 45 | 61 | 72 85 85 | 90 100 | 104
    let result = run("72 85 90 85 61 100 45 104", "50 70 90 100").unwrap();
    assert_eq!(result, expected(1, &[1, 3, 2], 1));
    assert_eq!(result.total(), 8);
}

#[test]
fn each_boundary_value_has_one_home() {
    let boundaries = "0 10 20 30";
    // The first boundary opens the first bin.
    assert_eq!(run("0", boundaries).unwrap(), expected(0, &[1, 0, 0], 0));
    // An inner boundary belongs to the bin it opens, not the one it closes.
    assert_eq!(run("10", boundaries).unwrap(), expected(0, &[0, 1, 0], 0));
    assert_eq!(run("20", boundaries).unwrap(), expected(0, &[0, 0, 1], 0));
    // The last boundary opens no bin, so the last bin keeps it.
    assert_eq!(run("30", boundaries).unwrap(), expected(0, &[0, 0, 1], 0));
}

#[test]
fn the_smallest_step_past_a_boundary_changes_the_bin() {
    // 18 decimal places is the most a Decimal can hold.
    let boundaries = "0 1 2";
    let cases = [
        ("-0.000000000000000001", expected(1, &[0, 0], 0)),
        ("0.999999999999999999", expected(0, &[1, 0], 0)),
        ("1.000000000000000001", expected(0, &[0, 1], 0)),
        ("1.999999999999999999", expected(0, &[0, 1], 0)),
        ("2.000000000000000001", expected(0, &[0, 0], 1)),
    ];
    for (value, want) in cases {
        assert_eq!(run(value, boundaries).unwrap(), want, "value {value}");
    }
}

#[test]
fn outside_values_are_counted_and_never_dropped() {
    let result = run("-5 0 3 9 10 11 99", "0 5 10").unwrap();
    assert_eq!(result, expected(1, &[2, 2], 2));
    assert_eq!(result.total(), 7);

    let all_outside = run("-1 -2 11", "0 5 10").unwrap();
    assert_eq!(all_outside, expected(2, &[0, 0], 1));
    assert_eq!(all_outside.total(), 3);
}

#[test]
fn a_float_would_put_these_values_in_the_wrong_bin() {
    // As floats, 0.1 + 0.2 is above 0.3 and 0.1 + 0.7 is below 0.8.
    let float = |text: &str| text.parse::<f64>().unwrap();
    assert!(float("0.1") + float("0.2") > float("0.3"));
    assert!(float("0.1") + float("0.7") < float("0.8"));

    let three_tenths = dec("0.1").checked_add(dec("0.2")).unwrap();
    let eight_tenths = dec("0.1").checked_add(dec("0.7")).unwrap();
    let limits = HistogramLimits::default();
    // 0.3 is the last boundary: a float sum would land in `above`.
    assert_eq!(
        histogram(&[three_tenths], &decs("0 0.3"), limits).unwrap(),
        expected(0, &[1], 0)
    );
    // 0.8 opens the second bin: a float sum would stay in the first.
    assert_eq!(
        histogram(&[eight_tenths], &decs("0 0.8 1"), limits).unwrap(),
        expected(0, &[0, 1], 0)
    );

    // Neighbours that share one float value still fall in different bins.
    let (low, high) = ("9007199254740992", "9007199254740993");
    assert_eq!(float(low), float(high));
    assert_eq!(
        run(&format!("{low} {high}"), &format!("0 {high} {high}.5")).unwrap(),
        expected(0, &[1, 1], 0)
    );
}

#[test]
fn different_spellings_of_one_number_count_the_same() {
    assert_eq!(
        run("1 1.0 1.000 01", "0 1.00 2").unwrap(),
        expected(0, &[0, 4], 0)
    );
    assert_eq!(run("0 -0 0.0", "0 1").unwrap(), expected(0, &[3], 0));
    // As boundaries, 1 and 1.0 are one number given twice.
    assert_eq!(
        run("", "1 1.0 2"),
        Err(HistogramError::DuplicateBoundary {
            position: 2,
            value: dec("1"),
        })
    );
}

#[test]
fn boundary_spelling_variants_give_the_same_histogram() {
    let values = decs("-1 0 0.5 1 1.5 2 3");
    let want = expected(1, &[2, 3], 1);
    for boundaries in ["0 1 2", "0.0 1.00 2.000", "-0 01.0 002.0", "-0.000 1 2.00"] {
        let got = histogram(&values, &decs(boundaries), HistogramLimits::default()).unwrap();
        assert_eq!(got, want, "boundaries {boundaries}");
        assert_eq!(got.total(), values.len());
    }
}

#[test]
fn repeated_values_each_count() {
    assert_eq!(
        run("5 5 5 5 2 2 5", "0 5 10").unwrap(),
        expected(0, &[2, 5], 0)
    );
}

#[test]
fn no_values_is_a_valid_all_zero_result() {
    let empty = run("", "0 5 10").unwrap();
    assert_eq!(empty, expected(0, &[0, 0], 0));
    assert_eq!(empty.total(), 0);
}

#[test]
fn a_bad_definition_is_an_error_with_or_without_values() {
    let cases = [
        ("", HistogramError::TooFewBoundaries { len: 0 }),
        ("5", HistogramError::TooFewBoundaries { len: 1 }),
        (
            "0 5 5 10",
            HistogramError::DuplicateBoundary {
                position: 3,
                value: dec("5"),
            },
        ),
        (
            "0 10 5",
            HistogramError::BoundaryOutOfOrder {
                position: 3,
                previous: dec("10"),
                value: dec("5"),
            },
        ),
        (
            // Falling order is not quietly reversed; the first problem is named.
            "10 5 5",
            HistogramError::BoundaryOutOfOrder {
                position: 2,
                previous: dec("10"),
                value: dec("5"),
            },
        ),
    ];
    for (boundaries, want) in cases {
        for values in ["", "1 5 7"] {
            let got = run(values, boundaries).unwrap_err();
            assert_eq!(got, want, "boundaries {boundaries:?}, values {values:?}");
            assert!(!got.is_uncatchable());
        }
    }
}

#[test]
fn input_order_does_not_change_the_result() {
    let mut values = decs("-1 0 3 5 5 7.5 10 12");
    let boundaries = decs("0 5 10");
    let limits = HistogramLimits::default();
    let want = expected(1, &[2, 4], 1);
    for _ in 0..values.len() {
        assert_eq!(histogram(&values, &boundaries, limits).unwrap(), want);
        values.rotate_left(1);
    }
    values.reverse();
    assert_eq!(histogram(&values, &boundaries, limits).unwrap(), want);
}

#[test]
fn inputs_are_unchanged_and_repeat_calls_agree() {
    let values = decs("9 1 5 1");
    let boundaries = decs("0 5 10");
    let (values_before, boundaries_before) = (values.clone(), boundaries.clone());
    let limits = HistogramLimits::default();
    let first = histogram(&values, &boundaries, limits);
    assert_eq!(first, histogram(&values, &boundaries, limits));
    assert_eq!(values, values_before);
    assert_eq!(boundaries, boundaries_before);
}

#[test]
fn matches_a_plain_scan_of_every_bin() {
    // A separate, slower rule for each bin, over quarter steps from -3 to 13.
    let values: Vec<Decimal> = (-12..=52)
        .map(|n| Decimal::from(n).checked_div(Decimal::from(4)).unwrap())
        .collect();
    for text in ["0 10", "0 5 10", "-1 0.25 0.5 7 9.75", "1 2 3 4 5 6 7 8"] {
        let edges = decs(text);
        let bins = edges.len() - 1;
        let count = |keep: &dyn Fn(Decimal) -> bool| values.iter().filter(|v| keep(**v)).count();
        let counts: Vec<usize> = (0..bins)
            .map(|bin| {
                let (low, high) = (edges[bin], edges[bin + 1]);
                let is_last = bin + 1 == bins;
                count(&|v| v >= low && (v < high || (is_last && v == high)))
            })
            .collect();
        let want = expected(
            count(&|v| v < edges[0]),
            &counts,
            count(&|v| v > edges[bins]),
        );
        let got = histogram(&values, &edges, HistogramLimits::default()).unwrap();
        assert_eq!(got, want, "boundaries {text}");
        assert_eq!(got.total(), values.len(), "boundaries {text}");
    }
}

#[test]
fn agrees_with_the_statistics_surface_histogram() {
    // #253 makes equal-width bins from the smallest to the largest value.
    use statistics_surface_prototype::{StatsLimits, histogram as equal_width};
    let limits = StatsLimits {
        max_items: 16,
        max_bins: 8,
        max_steps: 64,
    };
    let cases: [(&[i64], &str); 4] = [
        (&[2, 4, 4, 4, 5, 5, 7, 9], "2 5.5 9"),
        // 2, 4 and 6 sit on inner boundaries and 8 on the last one.
        (&[0, 2, 2, 4, 6, 8, 8], "0 2 4 6 8"),
        (&[-4, -2, 0, 1, 4], "-4 0 4"),
        // Equal values have no span; both put every value in the first bin.
        (&[5, 5, 5], "5 6"),
    ];
    for (values, boundaries) in cases {
        let edges = decs(boundaries);
        let wide: Vec<i128> = values.iter().map(|v| i128::from(*v)).collect();
        let exact: Vec<Decimal> = values.iter().map(|v| Decimal::from(*v)).collect();
        let theirs = equal_width(&wide, edges.len() - 1, limits).unwrap();
        let ours = histogram(&exact, &edges, HistogramLimits::default()).unwrap();
        assert_eq!(ours, expected(0, &theirs.bins, 0), "values {values:?}");
    }
}

#[test]
fn bounded_enumeration_conserves_counts_and_ignores_order() {
    // Every dataset up to length 4 over a small exact-number alphabet, for
    // three boundary shapes. The reference rule is a direct scan, not a
    // binary search, and all orderings of one multiset must agree.
    let alphabet = decs("-2 -1 -0.5 0 0.5 1 2");
    let boundary_sets = ["-1 0 1 2", "-2 -0.5 0.5 2.5", "0 1"];
    for boundaries in boundary_sets {
        let edges = decs(boundaries);
        let bins = edges.len() - 1;
        let limits = HistogramLimits::default();
        let mut seen: std::collections::HashMap<Vec<Decimal>, Histogram> =
            std::collections::HashMap::new();
        for len in 0..=4u32 {
            let total = u32::try_from(alphabet.len()).unwrap().pow(len);
            for mut code in 0..total {
                let mut values = Vec::with_capacity(len as usize);
                for _ in 0..len {
                    let index = (code % alphabet.len() as u32) as usize;
                    code /= alphabet.len() as u32;
                    values.push(alphabet[index]);
                }
                let got = histogram(&values, &edges, limits).unwrap();
                assert_eq!(got.total(), values.len(), "values {values:?}");
                let mut want = Histogram {
                    below: 0,
                    counts: vec![0; bins],
                    above: 0,
                };
                for &value in &values {
                    if value < edges[0] {
                        want.below += 1;
                    } else if value > edges[bins] {
                        want.above += 1;
                    } else {
                        let bin = (0..bins)
                            .find(|&index| {
                                let (low, high) = (edges[index], edges[index + 1]);
                                value >= low
                                    && (value < high || (index + 1 == bins && value == high))
                            })
                            .expect("value inside boundaries belongs to a bin");
                        want.counts[bin] += 1;
                    }
                }
                assert_eq!(got, want, "boundaries {boundaries}, values {values:?}");
                let mut key = values.clone();
                key.sort();
                if let Some(first) = seen.get(&key) {
                    assert_eq!(&got, first, "order changed result for {values:?}");
                } else {
                    seen.insert(key, got);
                }
            }
        }
    }
}

#[test]
fn extreme_numbers_do_not_overflow() {
    let (smallest, largest) = ("-9223372036854775808", "9223372036854775807");
    assert_eq!(
        run(
            &format!("{smallest} 0 {largest}"),
            &format!("{smallest} 0 {largest}")
        )
        .unwrap(),
        expected(0, &[1, 2], 0)
    );
}

#[test]
fn limits_accept_the_exact_size_and_refuse_one_more() {
    let values = decs("1 2 3");
    let boundaries = decs("0 2 4");
    let needed = steps_needed(3, 3);
    // 3 boundaries, then 3 values at 3 comparisons and 1 count each.
    assert_eq!(needed, 15);
    let exact = HistogramLimits {
        max_values: 3,
        max_boundaries: 3,
        max_steps: needed,
    };
    assert_eq!(
        histogram(&values, &boundaries, exact).unwrap(),
        expected(0, &[1, 2], 0)
    );

    let cases = [
        (
            HistogramLimits {
                max_values: 2,
                ..exact
            },
            HistogramError::TooManyValues { len: 3, max: 2 },
        ),
        (
            HistogramLimits {
                max_boundaries: 2,
                ..exact
            },
            HistogramError::TooManyBoundaries { len: 3, max: 2 },
        ),
        (
            HistogramLimits {
                max_steps: needed - 1,
                ..exact
            },
            HistogramError::TooManySteps {
                needed,
                max: needed - 1,
            },
        ),
    ];
    for (limits, want) in cases {
        let got = histogram(&values, &boundaries, limits).unwrap_err();
        assert_eq!(got, want);
        assert!(got.is_uncatchable());
    }
}

#[test]
fn default_limits_are_the_existing_list_and_run_limits() {
    let limits = HistogramLimits::default();
    assert_eq!(limits.max_values, DEFAULT_MAX_LIST_ELEMENTS);
    assert_eq!(limits.max_boundaries, DEFAULT_MAX_LIST_ELEMENTS);
    assert_eq!(limits.max_steps, DEFAULT_MAX_RUN_ITERATIONS);

    // Two full lists fit: one value on every boundary.
    assert_eq!(
        steps_needed(DEFAULT_MAX_LIST_ELEMENTS, DEFAULT_MAX_LIST_ELEMENTS),
        170_000
    );
    let mut full: Vec<Decimal> = (0..DEFAULT_MAX_LIST_ELEMENTS as i64)
        .map(Decimal::from)
        .collect();
    let result = histogram(&full, &full, limits).unwrap();
    assert_eq!(result.total(), DEFAULT_MAX_LIST_ELEMENTS);
    assert_eq!(result.counts.len(), DEFAULT_MAX_LIST_ELEMENTS - 1);
    // Only the last bin holds two: the boundary that opens it and the last one.
    let (last, others) = result.counts.split_last().unwrap();
    assert_eq!(*last, 2);
    assert!(others.iter().all(|count| *count == 1));

    // One more of either is refused.
    let boundaries = decs("0 1");
    full.push(Decimal::from(DEFAULT_MAX_LIST_ELEMENTS as i64));
    let (len, max) = (DEFAULT_MAX_LIST_ELEMENTS + 1, DEFAULT_MAX_LIST_ELEMENTS);
    assert_eq!(
        histogram(&full, &boundaries, limits),
        Err(HistogramError::TooManyValues { len, max })
    );
    assert_eq!(
        histogram(&[], &full, limits),
        Err(HistogramError::TooManyBoundaries { len, max })
    );
}

#[test]
fn a_limit_is_reported_before_a_bad_definition() {
    let limits = HistogramLimits {
        max_boundaries: 2,
        ..HistogramLimits::default()
    };
    assert_eq!(
        histogram(&[], &decs("3 2 1"), limits),
        Err(HistogramError::TooManyBoundaries { len: 3, max: 2 })
    );
}

#[test]
fn step_count_cannot_wrap() {
    assert_eq!(steps_needed(usize::MAX, usize::MAX), usize::MAX);
    assert_eq!(steps_needed(0, 0), 0);
}

#[test]
fn messages_name_the_problem_in_plain_english() {
    let message = |boundaries| run("", boundaries).unwrap_err().to_string();
    assert_eq!(
        message("5"),
        "A histogram needs at least 2 boundaries, but got 1."
    );
    assert_eq!(
        message("0 2.50 2.5"),
        "Boundary 3 repeats 2.5. Each boundary must be larger than the one before it."
    );
    assert_eq!(
        message("0 10 5"),
        "Boundary 3 is 5, which is smaller than 10 before it. List boundaries from smallest to largest."
    );
    assert_eq!(
        HistogramError::TooManyValues { len: 11, max: 10 }.to_string(),
        "Got 11 values, but the limit is 10."
    );
    assert_eq!(
        HistogramError::TooManyBoundaries { len: 11, max: 10 }.to_string(),
        "Got 11 boundaries, but the limit is 10."
    );
    assert_eq!(
        HistogramError::TooManySteps {
            needed: 11,
            max: 10
        }
        .to_string(),
        "This histogram needs 11 steps, but the limit is 10."
    );
}
