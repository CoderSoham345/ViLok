#![forbid(unsafe_code)]

#[path = "../src/statistics_surface_prototype.rs"]
mod statistics_surface_prototype;

use statistics_surface_prototype::{
    StatsErrorKind, StatsLimits, count, histogram, mean_x100, median_x100, min_max,
    quantile_nearest_rank, sum, variance_population_x100, variance_sample_x100,
};

fn lim() -> StatsLimits {
    StatsLimits {
        max_items: 16,
        max_bins: 8,
        max_steps: 64,
    }
}

#[test]
fn matches_known_hand_worked_statistics() {
    let data = [2, 4, 4, 4, 5, 5, 7, 9];
    assert_eq!(count(&data, lim()).unwrap(), 8);
    assert_eq!(sum(&data, lim()).unwrap(), 40);
    assert_eq!(min_max(&data, lim()).unwrap(), (2, 9));
    assert_eq!(mean_x100(&data, lim()).unwrap(), 500);
    assert_eq!(median_x100(&data, lim()).unwrap(), 450);
    assert_eq!(variance_population_x100(&data, lim()).unwrap(), 400);
    assert_eq!(variance_sample_x100(&data, lim()).unwrap(), 457);
    assert_eq!(quantile_nearest_rank(&data, 50, lim()).unwrap(), 4);
    assert_eq!(quantile_nearest_rank(&data, 90, lim()).unwrap(), 9);
    let h = histogram(&data, 2, lim()).unwrap();
    assert_eq!((h.min, h.max, h.bins), (2, 9, vec![6, 2]));
}

#[test]
fn rejects_empty_small_and_invalid_inputs() {
    let empty: [i128; 0] = [];
    assert_eq!(count(&empty, lim()).unwrap(), 0);
    assert_eq!(sum(&empty, lim()).unwrap(), 0);
    assert_eq!(
        min_max(&empty, lim()).unwrap_err().kind,
        StatsErrorKind::EmptyInput
    );
    assert_eq!(
        mean_x100(&empty, lim()).unwrap_err().kind,
        StatsErrorKind::EmptyInput
    );
    assert_eq!(
        median_x100(&empty, lim()).unwrap_err().kind,
        StatsErrorKind::EmptyInput
    );
    assert_eq!(
        variance_population_x100(&empty, lim()).unwrap_err().kind,
        StatsErrorKind::EmptyInput
    );
    assert_eq!(
        quantile_nearest_rank(&empty, 50, lim()).unwrap_err().kind,
        StatsErrorKind::EmptyInput
    );
    assert_eq!(
        histogram(&empty, 2, lim()).unwrap_err().kind,
        StatsErrorKind::EmptyInput
    );
    assert_eq!(
        variance_sample_x100(&[5], lim()).unwrap_err().kind,
        StatsErrorKind::InsufficientSample
    );
    assert_eq!(
        quantile_nearest_rank(&[5], 0, lim()).unwrap_err().kind,
        StatsErrorKind::InvalidQuantile
    );
    assert_eq!(
        histogram(&[5], 0, lim()).unwrap_err().kind,
        StatsErrorKind::InvalidBinCount
    );
}

#[test]
fn enforces_limits_and_overflow_atomically() {
    let data = [1, 2, 3];
    let ei = count(
        &data,
        StatsLimits {
            max_items: 2,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(ei.kind, StatsErrorKind::ItemLimitExceeded);
    assert!(ei.is_uncatchable());
    let eb = histogram(
        &data,
        4,
        StatsLimits {
            max_bins: 2,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(eb.kind, StatsErrorKind::BinLimitExceeded);
    assert!(eb.is_uncatchable());
    let es = sum(
        &data,
        StatsLimits {
            max_steps: 2,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(es.kind, StatsErrorKind::StepLimitExceeded);
    assert!(es.is_uncatchable());
    let eo = sum(&[i128::MAX, 1], lim()).unwrap_err();
    assert_eq!(eo.kind, StatsErrorKind::Overflow);
    assert!(eo.is_uncatchable());
}

#[test]
fn matches_non_integral_mean_and_exact_variance_and_sort_budget() {
    let d = [1, 2, 2];
    assert_eq!(mean_x100(&d, lim()).unwrap(), 167);
    assert_eq!(variance_population_x100(&d, lim()).unwrap(), 22);
    assert_eq!(variance_sample_x100(&d, lim()).unwrap(), 33);
    let es = median_x100(
        &[4, 3, 2, 1],
        StatsLimits {
            max_steps: 4,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(es.kind, StatsErrorKind::StepLimitExceeded);
    assert!(es.is_uncatchable());
}
