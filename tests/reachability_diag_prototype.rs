#![forbid(unsafe_code)]

#[path = "../src/reachability_diag_prototype.rs"]
mod reachability_diag_prototype;

use reachability_diag_prototype::{
    ByteSpan, CondKind, DEFAULT_MAX_NODES, DiagnosticKind, MAX_NESTING_DEPTH, Stmt, analyze_block,
};

fn span(start: usize, end: usize) -> ByteSpan {
    ByteSpan { start, end }
}

#[test]
fn reports_unreachable_after_return_break_and_continue() {
    let block = vec![
        Stmt::Loop {
            span: span(0, 60),
            body: vec![
                Stmt::Break { span: span(10, 15) },
                Stmt::Normal { span: span(16, 25) },
            ],
        },
        Stmt::Return { span: span(61, 70) },
        Stmt::Normal { span: span(71, 80) },
    ];

    let report = analyze_block(&block, DEFAULT_MAX_NODES);
    assert!(!report.truncated);
    assert_eq!(report.diagnostics.len(), 2);
    assert_eq!(
        report.diagnostics[0].kind,
        DiagnosticKind::UnreachableStatement
    );
    assert_eq!(report.diagnostics[0].span, span(16, 25));
    assert_eq!(
        report.diagnostics[1].kind,
        DiagnosticKind::UnreachableStatement
    );
    assert_eq!(report.diagnostics[1].span, span(71, 80));
}

#[test]
fn reports_redundant_constant_conditions_and_dead_followthrough() {
    let block = vec![
        Stmt::Branch {
            span: span(0, 30),
            cond: CondKind::AlwaysTrue,
            then_body: vec![Stmt::Return { span: span(10, 18) }],
            else_body: vec![Stmt::Normal { span: span(20, 28) }],
        },
        Stmt::Normal { span: span(31, 40) },
    ];

    let report = analyze_block(&block, DEFAULT_MAX_NODES);
    assert_eq!(report.diagnostics.len(), 2);
    assert_eq!(
        report.diagnostics[0].kind,
        DiagnosticKind::RedundantConditionTrue
    );
    assert_eq!(
        report.diagnostics[1].kind,
        DiagnosticKind::UnreachableStatement
    );
    assert_eq!(report.diagnostics[1].span, span(31, 40));

    let false_branch = vec![Stmt::Branch {
        span: span(0, 20),
        cond: CondKind::AlwaysFalse,
        then_body: vec![Stmt::Return { span: span(5, 10) }],
        else_body: vec![Stmt::Normal { span: span(12, 18) }],
    }];
    let false_report = analyze_block(&false_branch, DEFAULT_MAX_NODES);
    assert_eq!(false_report.diagnostics.len(), 1);
    assert_eq!(
        false_report.diagnostics[0].kind,
        DiagnosticKind::RedundantConditionFalse
    );
}

#[test]
fn conservative_for_uncertain_branch_and_try_otherwise() {
    let block = vec![
        Stmt::Try {
            span: span(0, 40),
            body: vec![Stmt::Return { span: span(5, 12) }],
            otherwise: vec![Stmt::Normal { span: span(20, 30) }],
        },
        // Must NOT be flagged unreachable because `otherwise` can fall through.
        Stmt::Normal { span: span(41, 50) },
        Stmt::Branch {
            span: span(51, 90),
            cond: CondKind::Uncertain,
            then_body: vec![Stmt::Continue { span: span(60, 68) }],
            else_body: vec![Stmt::Normal { span: span(75, 85) }],
        },
        Stmt::Normal { span: span(91, 99) },
    ];

    let report = analyze_block(&block, DEFAULT_MAX_NODES);
    assert!(report.diagnostics.is_empty());
}

#[test]
fn respects_work_limit_and_reports_truncation() {
    let block = vec![
        Stmt::Normal { span: span(0, 5) },
        Stmt::Normal { span: span(6, 10) },
        Stmt::Normal { span: span(11, 15) },
    ];

    let report = analyze_block(&block, 2);
    assert!(report.truncated);
    assert_eq!(report.nodes_visited, 2);
}

#[test]
fn deep_nesting_truncates_at_hard_depth_cap_regardless_of_max_nodes() {
    let mut nested = vec![
        Stmt::Return { span: span(0, 5) },
        Stmt::Normal { span: span(6, 10) },
    ];
    for i in 0..(MAX_NESTING_DEPTH + 10) {
        nested = vec![Stmt::Loop {
            span: span(i, i + 100),
            body: nested,
        }];
    }

    let report = analyze_block(&nested, usize::MAX);
    assert!(report.truncated);
    assert_eq!(report.nodes_visited, MAX_NESTING_DEPTH);
    assert!(report.diagnostics.is_empty());
}

#[test]
fn reversed_spans_are_rejected_and_counted() {
    let block = vec![
        Stmt::Return { span: span(0, 5) },
        Stmt::Normal { span: span(20, 10) },
        Stmt::Normal { span: span(21, 30) },
    ];

    let report = analyze_block(&block, DEFAULT_MAX_NODES);
    assert!(!report.truncated);
    assert_eq!(report.invalid_spans, 1);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].span, span(21, 30));
}
