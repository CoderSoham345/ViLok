#![forbid(unsafe_code)]

#[path = "../src/critical_path_schedule_prototype.rs"]
mod critical_path_schedule_prototype;

use critical_path_schedule_prototype::{
    ScheduleError, ScheduleLimits, TaskSpec, analyze_critical_path,
};
use vilok::decimal::Decimal;

fn d(s: &str) -> Decimal {
    Decimal::parse(s).unwrap()
}

fn task(id: u32, dur: &str) -> TaskSpec {
    TaskSpec {
        id,
        duration: d(dur),
    }
}

#[test]
fn five_task_report_workflow_with_parallel_stages() {
    // 1 (Outline: 2) -> 2 (Draft: 5) -> 5 (Publish: 1)  [total 8]
    // 1 (Outline: 2) -> 3 (Charts: 3) -> 4 (Review: 1) -> 5 (Publish: 1) [total 7, slack 1]
    let tasks = [
        task(1, "2"),
        task(2, "5"),
        task(3, "3"),
        task(4, "1"),
        task(5, "1"),
    ];
    let deps = [(1, 2), (1, 3), (3, 4), (2, 5), (4, 5)];

    let report = analyze_critical_path(&tasks, &deps, None, ScheduleLimits::default()).unwrap();
    assert_eq!(report.makespan, d("8"));
    assert_eq!(report.horizon, d("8"));
    assert_eq!(report.critical_path, vec![1, 2, 5]);
    assert_eq!(report.critical_tasks, vec![1, 2, 5]);

    // Task 3 and Task 4 each have slack 1.
    assert_eq!(report.schedules[2].slack, d("1"));
    assert!(!report.schedules[2].is_critical);
    assert_eq!(report.schedules[3].slack, d("1"));
    assert!(!report.schedules[3].is_critical);
}

#[test]
fn multiple_critical_paths_isolated_tasks_zero_durations_and_explicit_finish() {
    // Two equal critical paths: 10->20->40 (dur 4) and 10->30->40 (dur 4),
    // plus zero-duration milestone 40 and isolated task 99 (dur 2).
    let tasks = [
        task(10, "1"),
        task(20, "3"),
        task(30, "3"),
        task(40, "0"),
        task(99, "2"),
    ];
    let deps = [(10, 20), (10, 30), (20, 40), (30, 40)];

    let report = analyze_critical_path(&tasks, &deps, None, ScheduleLimits::default()).unwrap();
    assert_eq!(report.makespan, d("4"));
    // Stable declaration-order tie winner chooses 10 -> 20 -> 40.
    assert_eq!(report.critical_path, vec![10, 20, 40]);
    // Isolated task 99 has slack 2.
    assert_eq!(report.schedules[4].earliest_start, d("0"));
    assert_eq!(report.schedules[4].slack, d("2"));

    // Explicit finish of 6 shifts all latest starts by +2, so no task has zero slack.
    let relaxed =
        analyze_critical_path(&tasks, &deps, Some(d("6")), ScheduleLimits::default()).unwrap();
    assert_eq!(relaxed.horizon, d("6"));
    assert_eq!(relaxed.schedules[0].slack, d("2"));
    assert!(relaxed.critical_tasks.is_empty());
}

#[test]
fn cycles_overflow_bad_references_and_work_cap() {
    let cycle = analyze_critical_path(
        &[task(1, "1"), task(2, "1")],
        &[(1, 2), (2, 1)],
        None,
        ScheduleLimits::default(),
    )
    .unwrap_err();
    assert_eq!(cycle, ScheduleError::CycleDetected);

    let unknown = analyze_critical_path(
        &[task(1, "1")],
        &[(1, 999)],
        None,
        ScheduleLimits::default(),
    )
    .unwrap_err();
    assert_eq!(unknown, ScheduleError::UnknownTask(999));

    let overflow = analyze_critical_path(
        &[
            task(1, "9000000000000000000"),
            task(2, "9000000000000000000"),
        ],
        &[(1, 2)],
        None,
        ScheduleLimits::default(),
    )
    .unwrap_err();
    assert_eq!(overflow, ScheduleError::ArithmeticOverflow);

    let exhausted = analyze_critical_path(
        &[task(1, "1"), task(2, "2")],
        &[(1, 2)],
        None,
        ScheduleLimits {
            max_work: 2,
            ..ScheduleLimits::default()
        },
    )
    .unwrap_err();
    assert!(matches!(exhausted, ScheduleError::LimitExceeded(_)));
}
