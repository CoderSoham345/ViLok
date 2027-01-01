#![forbid(unsafe_code)]

#[path = "../src/task_effect_summary_prototype.rs"]
mod task_effect_summary_prototype;

use task_effect_summary_prototype::{
    AnalysisError, AnalysisReport, AnalyzerLimits, EffectSet, FIXED_SUMMARY_BYTES, LocalEffect,
    NonPureReason, Purity, TaskId, TaskNode, TaskSummary, analyze_task_effects,
};

fn id(name: &str) -> TaskId {
    TaskId::new(name)
}

fn effects(list: &[LocalEffect]) -> EffectSet {
    EffectSet::from_effects(list.iter().copied())
}

fn pure_effects() -> EffectSet {
    effects(&[
        LocalEffect::ValueCompute,
        LocalEffect::LocalStateRead,
        LocalEffect::LocalStateWrite,
    ])
}

fn find<'a>(report: &'a AnalysisReport, name: &str) -> &'a TaskSummary {
    report
        .summaries
        .iter()
        .find(|s| s.id.as_str() == name)
        .unwrap_or_else(|| panic!("missing summary for {name}"))
}

fn permutations<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
    if items.is_empty() {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    for i in 0..items.len() {
        let mut rest = items.to_vec();
        let head = rest.remove(i);
        for mut tail in permutations(&rest) {
            tail.insert(0, head.clone());
            out.push(tail);
        }
    }
    out
}

#[test]
fn pure_calculation_task_stays_pure() {
    let tasks = vec![TaskNode::with_effects("add_tax", pure_effects(), vec![])];
    let snapshot = tasks.clone();

    let report = analyze_task_effects(&tasks, AnalyzerLimits::default()).unwrap();
    assert_eq!(tasks, snapshot, "input must remain unchanged");
    assert_eq!(report.tasks_analyzed, 1);
    assert_eq!(report.edges_traversed, 0);

    let summary = find(&report, "add_tax");
    assert_eq!(summary.purity, Purity::Pure);
    assert_eq!(summary.first_reason, None);
    assert!(!summary.has_missing_metadata);
    assert!(!summary.has_unknown_callee);
    assert!(!summary.transitive_effects.has_observable());
    assert!(
        summary
            .transitive_effects
            .contains(LocalEffect::ValueCompute)
    );
    assert!(
        summary
            .transitive_effects
            .contains(LocalEffect::LocalStateRead)
    );
    assert!(
        summary
            .transitive_effects
            .contains(LocalEffect::LocalStateWrite)
    );
}

#[test]
fn interactive_report_calling_pure_helper() {
    let tasks = vec![
        TaskNode::with_effects("compute_total", pure_effects(), vec![]),
        TaskNode::with_effects(
            "show_report",
            effects(&[LocalEffect::UserInput, LocalEffect::UserOutput]),
            vec![id("compute_total")],
        ),
    ];

    let report = analyze_task_effects(&tasks, AnalyzerLimits::default()).unwrap();
    let helper = find(&report, "compute_total");
    assert_eq!(helper.purity, Purity::Pure);
    assert_eq!(helper.first_reason, None);

    let interactive = find(&report, "show_report");
    assert_eq!(interactive.purity, Purity::Impure);
    assert_eq!(
        interactive.first_reason,
        Some(NonPureReason::DirectEffect {
            effect: LocalEffect::UserInput
        })
    );
    assert!(
        interactive
            .transitive_effects
            .contains(LocalEffect::ValueCompute)
    );
    assert!(
        interactive
            .transitive_effects
            .contains(LocalEffect::UserOutput)
    );
}

#[test]
fn propagates_all_observable_effects_across_multi_level_chain() {
    for effect in [
        LocalEffect::UserInput,
        LocalEffect::UserOutput,
        LocalEffect::ExplicitFailure,
        LocalEffect::ExternalCapability,
    ] {
        let tasks = vec![
            TaskNode::with_effects("d_leaf", effects(&[effect]), vec![]),
            TaskNode::with_effects("c_mid", pure_effects(), vec![id("d_leaf")]),
            TaskNode::with_effects("b_mid", pure_effects(), vec![id("c_mid")]),
            TaskNode::with_effects("a_top", pure_effects(), vec![id("b_mid")]),
        ];

        let report = analyze_task_effects(&tasks, AnalyzerLimits::default()).unwrap();
        assert_eq!(report.edges_traversed, 3);

        let top = find(&report, "a_top");
        assert_eq!(top.purity, Purity::Impure);
        assert!(top.transitive_effects.contains(effect));
        assert_eq!(
            top.first_reason,
            Some(NonPureReason::InheritedEffect {
                via: id("b_mid"),
                source: id("d_leaf"),
                effect,
            })
        );
    }
}

#[test]
fn diamond_graphs_traverse_each_edge_once() {
    let pure_diamond = vec![
        TaskNode::with_effects("top", pure_effects(), vec![id("left"), id("right")]),
        TaskNode::with_effects("left", pure_effects(), vec![id("leaf")]),
        TaskNode::with_effects("right", pure_effects(), vec![id("leaf")]),
        TaskNode::with_effects("leaf", pure_effects(), vec![]),
    ];
    let report = analyze_task_effects(&pure_diamond, AnalyzerLimits::default()).unwrap();
    assert_eq!(report.edges_traversed, 4);
    assert_eq!(find(&report, "top").purity, Purity::Pure);
    // 3*V + E_decl + 2*E_uniq = 12 + 4 + 8 = 24
    assert_eq!(report.work_used, 24);

    let impure_diamond = vec![
        TaskNode::with_effects("top", pure_effects(), vec![id("right"), id("left")]),
        TaskNode::with_effects("left", pure_effects(), vec![id("leaf")]),
        TaskNode::with_effects("right", pure_effects(), vec![id("leaf")]),
        TaskNode::with_effects("leaf", EffectSet::single(LocalEffect::UserOutput), vec![]),
    ];
    let report = analyze_task_effects(&impure_diamond, AnalyzerLimits::default()).unwrap();
    assert_eq!(report.edges_traversed, 4);
    assert_eq!(
        find(&report, "top").first_reason,
        Some(NonPureReason::InheritedEffect {
            via: id("left"),
            source: id("leaf"),
            effect: LocalEffect::UserOutput,
        })
    );
}

#[test]
fn deep_stacked_diamonds_stay_linear() {
    let levels = 30usize;
    let mut tasks = Vec::new();
    for i in 0..levels {
        let next_a = format!("a_{:02}", i + 1);
        let next_b = format!("b_{:02}", i + 1);
        tasks.push(TaskNode::with_effects(
            format!("a_{i:02}"),
            pure_effects(),
            vec![id(&next_a), id(&next_b)],
        ));
        tasks.push(TaskNode::with_effects(
            format!("b_{i:02}"),
            pure_effects(),
            vec![id(&next_a), id(&next_b)],
        ));
    }
    tasks.push(TaskNode::with_effects(
        format!("a_{levels:02}"),
        EffectSet::single(LocalEffect::ExplicitFailure),
        vec![],
    ));
    tasks.push(TaskNode::with_effects(
        format!("b_{levels:02}"),
        pure_effects(),
        vec![],
    ));

    let v = 2 * (levels + 1);
    let e = 4 * levels;
    let report = analyze_task_effects(&tasks, AnalyzerLimits::default()).unwrap();
    assert_eq!(report.tasks_analyzed, v);
    assert_eq!(report.edges_traversed, e);
    assert_eq!(report.work_used, 3 * v + e + 2 * e);
    assert_eq!(find(&report, "a_00").purity, Purity::Impure);
}

#[test]
fn rejects_direct_and_indirect_cycles_with_valid_witness() {
    let direct = vec![TaskNode::with_effects(
        "self_loop",
        pure_effects(),
        vec![id("self_loop")],
    )];
    let snapshot = direct.clone();
    let err = analyze_task_effects(&direct, AnalyzerLimits::default()).unwrap_err();
    assert_eq!(direct, snapshot);
    assert!(!err.is_uncatchable());
    assert_eq!(
        err,
        AnalysisError::CycleDetected {
            path: vec![id("self_loop"), id("self_loop")]
        }
    );

    let indirect = vec![
        TaskNode::with_effects("entry", pure_effects(), vec![id("gamma")]),
        TaskNode::with_effects("gamma", pure_effects(), vec![id("alpha")]),
        TaskNode::with_effects("alpha", pure_effects(), vec![id("beta")]),
        TaskNode::with_effects("beta", pure_effects(), vec![id("gamma")]),
    ];
    let first_err = analyze_task_effects(&indirect, AnalyzerLimits::default()).unwrap_err();
    assert_eq!(
        first_err,
        AnalysisError::CycleDetected {
            path: vec![id("alpha"), id("beta"), id("gamma"), id("alpha")]
        }
    );

    // Every consecutive pair in the witness must be a real directed edge.
    if let AnalysisError::CycleDetected { path } = &first_err {
        assert_eq!(path.first(), path.last());
        for pair in path.windows(2) {
            let from = indirect.iter().find(|t| t.id == pair[0]).unwrap();
            assert!(
                from.callees.contains(&pair[1]),
                "missing edge {} -> {}",
                pair[0],
                pair[1]
            );
        }
    }

    // Reversing input order yields the exact same deterministic cycle witness.
    let mut reversed = indirect;
    reversed.reverse();
    assert_eq!(
        analyze_task_effects(&reversed, AnalyzerLimits::default()).unwrap_err(),
        first_err
    );
}

#[test]
fn unknown_callees_and_missing_metadata_propagate_conservatively() {
    let tasks = vec![
        TaskNode::with_effects("calls_unknown", pure_effects(), vec![id("missing_fn")]),
        TaskNode::with_effects("top_unknown", pure_effects(), vec![id("calls_unknown")]),
        TaskNode::with_missing_metadata("opaque_leaf", vec![]),
        TaskNode::with_effects("top_missing", pure_effects(), vec![id("opaque_leaf")]),
    ];

    let report = analyze_task_effects(&tasks, AnalyzerLimits::default()).unwrap();

    let u_leaf = find(&report, "calls_unknown");
    assert_eq!(u_leaf.purity, Purity::Unknown);
    assert!(u_leaf.has_unknown_callee);
    assert!(!u_leaf.has_missing_metadata);
    assert_eq!(
        u_leaf.first_reason,
        Some(NonPureReason::UnknownCallee {
            caller: id("calls_unknown"),
            callee: id("missing_fn"),
            via: None,
        })
    );

    let u_top = find(&report, "top_unknown");
    assert_eq!(u_top.purity, Purity::Unknown);
    assert!(u_top.has_unknown_callee);
    assert_eq!(
        u_top.first_reason,
        Some(NonPureReason::UnknownCallee {
            caller: id("calls_unknown"),
            callee: id("missing_fn"),
            via: Some(id("calls_unknown")),
        })
    );

    let m_leaf = find(&report, "opaque_leaf");
    assert_eq!(m_leaf.purity, Purity::Unknown);
    assert!(m_leaf.has_missing_metadata);
    assert_eq!(
        m_leaf.first_reason,
        Some(NonPureReason::MissingMetadata {
            source: id("opaque_leaf"),
            via: None,
        })
    );

    let m_top = find(&report, "top_missing");
    assert_eq!(m_top.purity, Purity::Unknown);
    assert!(m_top.has_missing_metadata);
    assert_eq!(
        m_top.first_reason,
        Some(NonPureReason::MissingMetadata {
            source: id("opaque_leaf"),
            via: Some(id("opaque_leaf")),
        })
    );
}

#[test]
fn known_impurity_takes_precedence_while_preserving_uncertainty_flags() {
    let tasks = vec![
        TaskNode::with_effects("noisy", EffectSet::single(LocalEffect::UserOutput), vec![]),
        TaskNode::with_missing_metadata("opaque", vec![]),
        TaskNode::with_effects(
            "mixed",
            pure_effects(),
            vec![id("opaque"), id("ghost"), id("noisy")],
        ),
        TaskNode::with_effects("caller", pure_effects(), vec![id("mixed")]),
    ];

    let report = analyze_task_effects(&tasks, AnalyzerLimits::default()).unwrap();
    let mixed = find(&report, "mixed");
    assert_eq!(mixed.purity, Purity::Impure);
    assert!(mixed.has_missing_metadata);
    assert!(mixed.has_unknown_callee);
    assert_eq!(
        mixed.first_reason,
        Some(NonPureReason::InheritedEffect {
            via: id("noisy"),
            source: id("noisy"),
            effect: LocalEffect::UserOutput,
        })
    );

    let caller = find(&report, "caller");
    assert_eq!(caller.purity, Purity::Impure);
    assert!(caller.has_missing_metadata);
    assert!(caller.has_unknown_callee);
    assert_eq!(
        caller.first_reason,
        Some(NonPureReason::InheritedEffect {
            via: id("mixed"),
            source: id("noisy"),
            effect: LocalEffect::UserOutput,
        })
    );
}

#[test]
fn deterministic_across_declaration_and_callee_permutations() {
    let base = vec![
        TaskNode::with_effects(
            "root",
            pure_effects(),
            vec![id("c_beta"), id("a_alpha"), id("ghost_z"), id("ghost_a")],
        ),
        TaskNode::with_effects(
            "a_alpha",
            effects(&[LocalEffect::ExternalCapability, LocalEffect::UserOutput]),
            vec![],
        ),
        TaskNode::with_effects("c_beta", EffectSet::single(LocalEffect::UserInput), vec![]),
    ];

    let expected = analyze_task_effects(&base, AnalyzerLimits::default()).unwrap();
    assert_eq!(
        find(&expected, "root").first_reason,
        Some(NonPureReason::InheritedEffect {
            via: id("a_alpha"),
            source: id("a_alpha"),
            effect: LocalEffect::UserOutput,
        })
    );

    for task_perm in permutations(&base) {
        let mut alt = task_perm;
        let root_idx = alt.iter().position(|t| t.id.as_str() == "root").unwrap();
        alt[root_idx].callees.reverse();
        let actual = analyze_task_effects(&alt, AnalyzerLimits::default()).unwrap();
        assert_eq!(actual, expected);
    }
}

#[test]
fn handles_empty_graph_duplicate_edges_and_malformed_inputs() {
    let empty = analyze_task_effects(&[], AnalyzerLimits::default()).unwrap();
    assert_eq!(empty.tasks_analyzed, 0);
    assert_eq!(empty.edges_traversed, 0);
    assert_eq!(empty.work_used, 0);
    assert_eq!(empty.output_bytes, 0);
    assert!(empty.summaries.is_empty());

    // Duplicate edges are counted against max_edges, then deduplicated for traversal.
    let dup_edges = vec![
        TaskNode::with_effects("caller", pure_effects(), vec![id("helper"), id("helper")]),
        TaskNode::with_effects("helper", pure_effects(), vec![]),
    ];
    let report = analyze_task_effects(&dup_edges, AnalyzerLimits::default()).unwrap();
    assert_eq!(report.edges_traversed, 1);
    // 3*2 + 2 declared + 2*1 unique = 10
    assert_eq!(report.work_used, 10);

    let dup_task = vec![
        TaskNode::with_effects("dup", pure_effects(), vec![]),
        TaskNode::with_effects("dup", pure_effects(), vec![]),
    ];
    let err = analyze_task_effects(&dup_task, AnalyzerLimits::default()).unwrap_err();
    assert!(!err.is_uncatchable());
    assert_eq!(err, AnalysisError::DuplicateTask { task: id("dup") });

    let empty_id = vec![TaskNode::with_effects("", pure_effects(), vec![])];
    assert_eq!(
        analyze_task_effects(&empty_id, AnalyzerLimits::default()).unwrap_err(),
        AnalysisError::EmptyIdentifier {
            task_index: 0,
            is_callee: false,
        }
    );

    let empty_callee = vec![TaskNode::with_effects("ok", pure_effects(), vec![id("")])];
    assert_eq!(
        analyze_task_effects(&empty_callee, AnalyzerLimits::default()).unwrap_err(),
        AnalysisError::EmptyIdentifier {
            task_index: 0,
            is_callee: true,
        }
    );
}

#[test]
fn enforces_exact_resource_limits_and_atomicity() {
    let tasks = vec![
        TaskNode::with_effects("a", pure_effects(), vec![id("b"), id("b")]),
        TaskNode::with_effects("b", pure_effects(), vec![id("c")]),
        TaskNode::with_effects("c", pure_effects(), vec![]),
    ];
    let baseline = analyze_task_effects(&tasks, AnalyzerLimits::default()).unwrap();
    let total_bytes = "a".len() + "b".len() + "b".len() + "b".len() + "c".len() + "c".len();
    let exact_output = 3 * (FIXED_SUMMARY_BYTES + 1);
    assert_eq!(baseline.output_bytes, exact_output);

    let exact = AnalyzerLimits {
        max_tasks: 3,
        max_edges: 3, // includes duplicate edge a -> b
        max_name_bytes: 1,
        max_total_name_bytes: total_bytes,
        max_traversal_depth: 3,
        max_work_steps: baseline.work_used,
        max_output_bytes: exact_output,
    };
    assert!(analyze_task_effects(&tasks, exact).is_ok());

    let snapshot = tasks.clone();

    let err = analyze_task_effects(
        &tasks,
        AnalyzerLimits {
            max_tasks: 2,
            ..exact
        },
    )
    .unwrap_err();
    assert!(err.is_uncatchable());
    assert_eq!(err, AnalysisError::TaskLimitExceeded { count: 3, max: 2 });

    let err = analyze_task_effects(
        &tasks,
        AnalyzerLimits {
            max_edges: 2,
            ..exact
        },
    )
    .unwrap_err();
    assert!(err.is_uncatchable());
    assert_eq!(err, AnalysisError::EdgeLimitExceeded { count: 3, max: 2 });

    let err = analyze_task_effects(
        &tasks,
        AnalyzerLimits {
            max_name_bytes: 0,
            ..exact
        },
    )
    .unwrap_err();
    assert!(err.is_uncatchable());
    assert_eq!(err, AnalysisError::NameByteLimitExceeded { len: 1, max: 0 });

    let err = analyze_task_effects(
        &tasks,
        AnalyzerLimits {
            max_total_name_bytes: total_bytes - 1,
            ..exact
        },
    )
    .unwrap_err();
    assert!(err.is_uncatchable());
    assert_eq!(
        err,
        AnalysisError::TotalNameByteLimitExceeded {
            total: total_bytes,
            max: total_bytes - 1,
        }
    );

    let err = analyze_task_effects(
        &tasks,
        AnalyzerLimits {
            max_traversal_depth: 2,
            ..exact
        },
    )
    .unwrap_err();
    assert!(err.is_uncatchable());
    assert_eq!(
        err,
        AnalysisError::TraversalDepthExceeded { depth: 3, max: 2 }
    );

    let err = analyze_task_effects(
        &tasks,
        AnalyzerLimits {
            max_work_steps: baseline.work_used - 1,
            ..exact
        },
    )
    .unwrap_err();
    assert!(err.is_uncatchable());
    assert_eq!(
        err,
        AnalysisError::WorkLimitExceeded {
            used: baseline.work_used,
            max: baseline.work_used - 1,
        }
    );

    let err = analyze_task_effects(
        &tasks,
        AnalyzerLimits {
            max_output_bytes: exact_output - 1,
            ..exact
        },
    )
    .unwrap_err();
    assert!(err.is_uncatchable());
    assert_eq!(
        err,
        AnalysisError::OutputByteLimitExceeded {
            needed: exact_output,
            max: exact_output - 1,
        }
    );

    assert_eq!(tasks, snapshot, "failures must never mutate input");
}

#[test]
fn display_and_smallest_unknown_callee_are_deterministic() {
    let tasks = vec![TaskNode::with_effects(
        "caller",
        EffectSet::EMPTY,
        vec![id("ghost_z"), id("ghost_a")],
    )];
    let report = analyze_task_effects(&tasks, AnalyzerLimits::default()).unwrap();
    let caller = find(&report, "caller");
    assert_eq!(caller.purity, Purity::Unknown);
    assert_eq!(caller.local_effects.unwrap().bits(), 0);
    assert!(caller.local_effects.unwrap().is_empty());
    assert_eq!(
        caller.first_reason,
        Some(NonPureReason::UnknownCallee {
            caller: id("caller"),
            callee: id("ghost_a"),
            via: None,
        })
    );

    let cycle = AnalysisError::CycleDetected {
        path: vec![id("a"), id("b"), id("a")],
    };
    assert_eq!(
        cycle.to_string(),
        "Recursive task call cycle detected: a -> b -> a."
    );
    assert_eq!(LocalEffect::UserOutput.to_string(), "user_output");
    assert!(LocalEffect::UserOutput.is_observable());
    assert!(!LocalEffect::ValueCompute.is_observable());
}

#[test]
fn traversal_depth_tracks_active_dfs_stack_not_longest_chain() {
    // Canonical order visits `a` first: a -> c -> d (depth 3).
    // Later `z` visits `b` -> `c` (already finalized at state 2), so active
    // stack depth never reaches 4 even though the longest chain z -> b -> c -> d has length 4.
    let tasks = vec![
        TaskNode::with_effects("z", pure_effects(), vec![id("b")]),
        TaskNode::with_effects("b", pure_effects(), vec![id("c")]),
        TaskNode::with_effects("a", pure_effects(), vec![id("c")]),
        TaskNode::with_effects("c", pure_effects(), vec![id("d")]),
        TaskNode::with_effects("d", pure_effects(), vec![]),
    ];
    let limits = AnalyzerLimits {
        max_traversal_depth: 3,
        ..AnalyzerLimits::default()
    };
    assert!(analyze_task_effects(&tasks, limits).is_ok());

    let tighter = AnalyzerLimits {
        max_traversal_depth: 2,
        ..limits
    };
    assert_eq!(
        analyze_task_effects(&tasks, tighter).unwrap_err(),
        AnalysisError::TraversalDepthExceeded { depth: 3, max: 2 }
    );
}

#[test]
fn output_byte_accounting_includes_inherited_reason_ids() {
    let tasks = vec![
        TaskNode::with_effects("top", pure_effects(), vec![id("mid")]),
        TaskNode::with_effects("mid", EffectSet::single(LocalEffect::UserOutput), vec![]),
    ];
    let report = analyze_task_effects(&tasks, AnalyzerLimits::default()).unwrap();
    // top: FIXED + "top"(3) + via "mid"(3) + source "mid"(3)
    // mid: FIXED + "mid"(3) + direct effect(0)
    let expected = 2 * FIXED_SUMMARY_BYTES + 3 + 3 + 3 + 3;
    assert_eq!(report.output_bytes, expected);

    let err = analyze_task_effects(
        &tasks,
        AnalyzerLimits {
            max_output_bytes: expected - 1,
            ..AnalyzerLimits::default()
        },
    )
    .unwrap_err();
    assert_eq!(
        err,
        AnalysisError::OutputByteLimitExceeded {
            needed: expected,
            max: expected - 1,
        }
    );
}
