#![forbid(unsafe_code)]

use vilok::duration_prototype::{DayDuration, DurationLimits};
use vilok::time_prototype::{TimeErrorKind, TimeOfDay, UtcOffset, hours_to_seconds};

#[test]
fn time_of_day_midnight_wrap_forward_and_backward() {
    let late = TimeOfDay::from_hms(23, 30, 0).expect("valid time");
    let (next, carry_fwd) = late.add_seconds(3_600).expect("add 1 hour");
    assert_eq!(next.format_hhmmss(), "00:30:00");
    assert_eq!(carry_fwd, 1);

    let early = TimeOfDay::from_hms(0, 15, 0).expect("valid time");
    let (prev, carry_back) = early.add_seconds(-3_600).expect("sub 1 hour");
    assert_eq!(prev.format_hhmmss(), "23:15:00");
    assert_eq!(carry_back, -1);
}

#[test]
fn utc_offset_validation_and_hours_conversion() {
    let ist = UtcOffset::from_minutes(330).expect("UTC+05:30");
    assert_eq!(ist.to_seconds(), 19_800);
    let min_off = UtcOffset::from_minutes(-840).expect("UTC-14:00");
    assert_eq!(min_off.to_seconds(), -50_400);
    let max_off = UtcOffset::from_minutes(840).expect("UTC+14:00");
    assert_eq!(max_off.to_seconds(), 50_400);

    let err = UtcOffset::from_minutes(841).expect_err("out of range");
    assert_eq!(err.kind, TimeErrorKind::InvalidOffset);
    assert!(!err.is_uncatchable());

    assert_eq!(hours_to_seconds(2).expect("2 hours"), 7_200);
    let ovf = hours_to_seconds(i64::MAX).expect_err("overflow");
    assert_eq!(ovf.kind, TimeErrorKind::ArithmeticOverflow);
    assert!(ovf.is_uncatchable());
}

#[test]
fn day_duration_negative_and_limit_bounds() {
    let limits = DurationLimits::new(-10, 10).expect("valid limits");
    let d1 = DayDuration::from_days(4, limits).expect("d1");
    let d2 = DayDuration::from_days(-6, limits).expect("d2");
    let sum = d1.add(d2, limits).expect("sum");
    assert_eq!(sum.days(), -2);

    assert!(
        d1.add(DayDuration::from_days(7, limits).expect("7"), limits)
            .is_err()
    );
}
