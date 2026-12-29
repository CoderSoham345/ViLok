#![forbid(unsafe_code)]

#[path = "../src/date_prototype.rs"]
mod date_prototype;

// The time proposal also models explicit offsets, which this same-day
// interval experiment deliberately does not use.
#[allow(dead_code)]
#[path = "../src/time_prototype.rs"]
mod time_prototype;

#[path = "../src/interval_merge_prototype.rs"]
mod interval_merge_prototype;

use date_prototype::CalendarDate;
use interval_merge_prototype::{
    Interval, MAX_INTERVALS, MAX_WORK, MergeError, MergeLimits, merge_dates, merge_times,
};
use time_prototype::TimeOfDay;

fn date(value: &str) -> CalendarDate {
    CalendarDate::parse_iso(value).unwrap()
}

fn between(start: &str, end: &str) -> Interval<CalendarDate> {
    Interval {
        start: date(start),
        end: date(end),
    }
}

fn time(minute: u32) -> TimeOfDay {
    TimeOfDay::from_hms(minute / 60, minute % 60, 0).unwrap()
}

fn slot(start: u32, end: u32) -> Interval<TimeOfDay> {
    Interval {
        start: time(start),
        end: time(end),
    }
}

#[test]
fn date_overlap_containment_duplicates_adjacency_and_gaps() {
    let input = [
        between("2028-03-10", "2028-03-15"),
        between("2028-02-28", "2028-03-01"),
        between("2028-03-01", "2028-03-06"),
        between("2028-02-29", "2028-03-02"),
        between("2028-02-28", "2028-03-01"),
        between("2028-03-03", "2028-03-04"),
    ];
    assert_eq!(
        merge_dates(&input, MergeLimits::default()).unwrap(),
        [
            between("2028-02-28", "2028-03-06"),
            between("2028-03-10", "2028-03-15"),
        ]
    );
}

#[test]
fn same_day_time_empty_intervals_do_not_bridge_gaps() {
    let input = [
        slot(60, 120),
        slot(120, 120),
        slot(121, 180),
        slot(80, 80),
        slot(0, 0),
    ];
    assert_eq!(
        merge_times(&input, MergeLimits::default()).unwrap(),
        [slot(60, 120), slot(121, 180)]
    );
    assert_eq!(
        merge_times(&[slot(0, 0), slot(60, 60)], MergeLimits::default()).unwrap(),
        []
    );
    assert_eq!(
        merge_times(&[slot(0, 60)], MergeLimits::default()).unwrap(),
        [slot(0, 60)]
    );
    assert_eq!(merge_times(&[], MergeLimits::default()).unwrap(), []);
}

#[test]
fn rejects_reversed_without_mutating_input_or_wrapping_midnight() {
    let input = [slot(0, 1), slot(1380, 60), slot(2, 3)];
    let original = input;
    assert_eq!(
        merge_times(&input, MergeLimits::default()),
        Err(MergeError::ReversedInterval { index: 1 })
    );
    assert_eq!(input, original);
    assert_eq!(
        merge_dates(
            &[between("2027-01-02", "2027-01-01")],
            MergeLimits::default()
        ),
        Err(MergeError::ReversedInterval { index: 0 })
    );
}

#[test]
fn extreme_valid_endpoints_need_no_sentinel_or_arithmetic() {
    let date_range = between("0001-01-01", "9999-12-31");
    assert_eq!(
        merge_dates(
            &[between("9999-12-30", "9999-12-31"), date_range],
            MergeLimits::default()
        )
        .unwrap(),
        [date_range]
    );
    let end = TimeOfDay::from_hms(23, 59, 59).unwrap();
    let time_range = Interval {
        start: time(0),
        end,
    };
    assert_eq!(
        merge_times(
            &[Interval { start: end, end }, time_range],
            MergeLimits::default()
        )
        .unwrap(),
        [time_range]
    );
    assert!(CalendarDate::parse_iso("1900-02-29").is_err());
    assert!(TimeOfDay::from_hms(24, 0, 0).is_err());
}

#[test]
fn all_permutations_produce_the_same_idempotent_union() {
    let input = [slot(60, 90), slot(0, 60), slot(80, 120), slot(150, 180)];
    let expected = [slot(0, 120), slot(150, 180)];
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                for d in 0..4 {
                    let indexes = [a, b, c, d];
                    if (0..4).all(|i| indexes.contains(&i)) {
                        let permutation = indexes.map(|i| input[i]);
                        let result = merge_times(&permutation, MergeLimits::default()).unwrap();
                        assert_eq!(result, expected);
                        assert_eq!(
                            merge_times(&result, MergeLimits::default()).unwrap(),
                            result
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn small_exhaustive_pairs_preserve_the_exact_half_open_membership() {
    for a in 0..=5 {
        for b in a..=5 {
            for c in 0..=5 {
                for d in c..=5 {
                    let input = [slot(a, b), slot(c, d)];
                    let output = merge_times(&input, MergeLimits::default()).unwrap();
                    for point in (0..=5).map(time) {
                        let includes = |intervals: &[Interval<TimeOfDay>]| {
                            intervals.iter().any(|x| x.start <= point && point < x.end)
                        };
                        assert_eq!(includes(&input), includes(&output));
                    }
                    assert!(output.iter().all(|x| x.start < x.end));
                    assert!(output.windows(2).all(|pair| pair[0].end < pair[1].start));
                }
            }
        }
    }
}

#[test]
fn count_and_work_limits_are_charged_before_processing() {
    let input = [slot(4, 5), slot(3, 4), slot(0, 0)];
    let mut limits = MergeLimits {
        max_intervals: 2,
        max_work: MAX_WORK,
    };
    assert_eq!(
        merge_times(&input, limits),
        Err(MergeError::TooManyIntervals)
    );
    limits.max_intervals = 3;
    // Three elements, two passes: 3 * (5 + 2 * 2) = 27.
    limits.max_work = 26;
    assert_eq!(merge_times(&input, limits), Err(MergeError::WorkLimit));
    limits.max_work = 27;
    assert_eq!(merge_times(&input, limits).unwrap(), [slot(3, 5)]);
    limits.max_work = 0;
    assert!(merge_times(&[], limits).unwrap().is_empty());
    assert_eq!(
        merge_times(&[slot(1, 0)], limits),
        Err(MergeError::WorkLimit)
    );
}

#[test]
fn hard_caps_cannot_be_raised_and_maximum_sized_input_is_supported() {
    let host = MergeLimits {
        max_intervals: usize::MAX,
        max_work: usize::MAX,
    };
    let duplicate = slot(10, 20);
    let mut input = vec![duplicate; MAX_INTERVALS];
    assert_eq!(merge_times(&input, host).unwrap(), [duplicate]);
    assert_eq!(
        merge_times(
            &input,
            MergeLimits {
                max_intervals: MAX_INTERVALS,
                max_work: MAX_WORK - 1
            }
        ),
        Err(MergeError::WorkLimit)
    );
    input.push(duplicate);
    assert_eq!(merge_times(&input, host), Err(MergeError::TooManyIntervals));
}
