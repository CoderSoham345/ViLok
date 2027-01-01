#![forbid(unsafe_code)]

#[path = "../src/task_perf_report_prototype.rs"]
mod task_perf_report_prototype;

use task_perf_report_prototype::{ReportLimits, TaskTraceEvent, build_task_perf_report};

#[test]
fn empty_trace_returns_empty_report() {
    let report = build_task_perf_report(&[], false, ReportLimits::default());
    assert!(report.tasks.is_empty());
    assert!(report.call_paths.is_empty());
    assert_eq!(report.total_steps, 0);
    assert_eq!(report.events_processed, 0);
    assert_eq!(report.unclosed_frames, 0);
    assert!(!report.truncated);
}

#[test]
fn nested_and_repeated_calls_compute_inclusive_and_exclusive_steps() {
    let events = vec![
        TaskTraceEvent::Enter {
            task_name: "outer".to_string(),
        },
        TaskTraceEvent::Step { count: 2 },
        TaskTraceEvent::Enter {
            task_name: "inner".to_string(),
        },
        TaskTraceEvent::Step { count: 5 },
        TaskTraceEvent::Exit {
            task_name: "inner".to_string(),
        },
        TaskTraceEvent::Enter {
            task_name: "inner".to_string(),
        },
        TaskTraceEvent::Step { count: 3 },
        TaskTraceEvent::Exit {
            task_name: "inner".to_string(),
        },
        TaskTraceEvent::Step { count: 1 },
        TaskTraceEvent::Exit {
            task_name: "outer".to_string(),
        },
    ];

    let report = build_task_perf_report(&events, false, ReportLimits::default());
    assert!(!report.truncated);
    assert_eq!(report.unclosed_frames, 0);
    assert_eq!(report.total_steps, 11);

    assert_eq!(report.tasks[0].task_name, "outer");
    assert_eq!(report.tasks[0].call_count, 1);
    assert_eq!(report.tasks[0].inclusive_steps, 11);
    assert_eq!(report.tasks[0].exclusive_steps, 3);

    assert_eq!(report.tasks[1].task_name, "inner");
    assert_eq!(report.tasks[1].call_count, 2);
    assert_eq!(report.tasks[1].inclusive_steps, 8);
    assert_eq!(report.tasks[1].exclusive_steps, 8);

    assert_eq!(report.call_paths[0].path, "outer");
    assert_eq!(report.call_paths[1].path, "outer>inner");
    assert_eq!(report.call_paths[1].call_count, 2);
    assert_eq!(report.call_paths[1].inclusive_steps, 8);
}

#[test]
fn deterministic_tie_ordering_uses_name() {
    let events = vec![
        TaskTraceEvent::Enter {
            task_name: "zeta".to_string(),
        },
        TaskTraceEvent::Step { count: 4 },
        TaskTraceEvent::Exit {
            task_name: "zeta".to_string(),
        },
        TaskTraceEvent::Enter {
            task_name: "alpha".to_string(),
        },
        TaskTraceEvent::Step { count: 4 },
        TaskTraceEvent::Exit {
            task_name: "alpha".to_string(),
        },
    ];

    let report = build_task_perf_report(&events, false, ReportLimits::default());
    assert_eq!(report.tasks[0].task_name, "alpha");
    assert_eq!(report.tasks[1].task_name, "zeta");
}

#[test]
fn incomplete_truncated_trace_flushes_open_frames() {
    let events = vec![
        TaskTraceEvent::Enter {
            task_name: "root".to_string(),
        },
        TaskTraceEvent::Step { count: 3 },
        TaskTraceEvent::Error,
    ];

    let report = build_task_perf_report(&events, true, ReportLimits::default());
    assert!(report.truncated);
    assert_eq!(report.unclosed_frames, 1);
    assert_eq!(report.error_events, 1);
    assert_eq!(report.tasks[0].inclusive_steps, 3);
}

#[test]
fn bounded_aggregation_caps_tasks_and_events() {
    let events = vec![
        TaskTraceEvent::Enter {
            task_name: "a".to_string(),
        },
        TaskTraceEvent::Exit {
            task_name: "a".to_string(),
        },
        TaskTraceEvent::Enter {
            task_name: "b".to_string(),
        },
        TaskTraceEvent::Exit {
            task_name: "b".to_string(),
        },
        TaskTraceEvent::Enter {
            task_name: "c".to_string(),
        },
        TaskTraceEvent::Exit {
            task_name: "c".to_string(),
        },
    ];
    let limits = ReportLimits {
        max_tasks: 2,
        max_paths: 2,
        max_events: 5,
        max_depth: 4,
    };
    let report = build_task_perf_report(&events, false, limits);
    assert!(report.truncated);
    assert_eq!(report.events_processed, 5);
    assert_eq!(report.tasks.len(), 2);
    assert_eq!(report.call_paths.len(), 2);
}
