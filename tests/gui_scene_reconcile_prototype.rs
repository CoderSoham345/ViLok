#![forbid(unsafe_code)]

#[path = "../src/gui_scene_reconcile_prototype.rs"]
mod gui_scene_reconcile_prototype;

use std::collections::BTreeMap;

use gui_scene_reconcile_prototype::{
    ChangeOp, ControlKey, ControlKind, ControlProps, ControlState, ReconcileBudget, ReconcileError,
    RuntimeState, Scene, SceneNode, reconcile,
};

fn node(key: u64, parent: Option<u64>, kind: ControlKind, label: &str) -> SceneNode {
    SceneNode::new(
        ControlKey(key),
        parent.map(ControlKey),
        kind,
        ControlProps::new(label, true, true),
    )
}

fn calculator_simple_scene(focus: Option<u64>) -> Scene {
    Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Calculator"),
            node(2, Some(1), ControlKind::Label, "Simple Mode"),
            node(3, Some(1), ControlKind::NumberBox, "First"),
            node(4, Some(1), ControlKind::NumberBox, "Second"),
            node(5, Some(1), ControlKind::Button, "+"),
            node(6, Some(1), ControlKind::Button, "-"),
            node(7, Some(1), ControlKind::NumberOutput, "Result"),
        ],
        focus.map(ControlKey),
    )
}

fn calculator_advanced_scene(focus: Option<u64>) -> Scene {
    Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Calculator"),
            node(3, Some(1), ControlKind::NumberBox, "First"),
            node(4, Some(1), ControlKind::NumberBox, "Second"),
            node(5, Some(1), ControlKind::Button, "Add (+)"),
            node(6, Some(1), ControlKind::Button, "-"),
            node(8, Some(1), ControlKind::Button, "*"),
            node(9, Some(1), ControlKind::Button, "/"),
            node(10, Some(1), ControlKind::Toggle, "Scientific"),
            node(11, Some(1), ControlKind::Row, "Output Row"),
            node(7, Some(11), ControlKind::NumberOutput, "Result"),
        ],
        focus.map(ControlKey),
    )
}

#[test]
fn calculator_simple_to_advanced_and_back_preserves_state_and_focus() {
    let simple = calculator_simple_scene(None);
    let advanced = calculator_advanced_scene(None);

    let mut states = BTreeMap::new();
    states.insert(
        ControlKey(3),
        ControlState::NumberDraft {
            raw: "12.5".into(),
            valid: true,
        },
    );
    states.insert(
        ControlKey(4),
        ControlState::NumberDraft {
            raw: "3.5".into(),
            valid: true,
        },
    );
    let runtime = RuntimeState {
        states,
        focus: Some(ControlKey(3)),
    };

    let plan = reconcile(&simple, &advanced, &runtime, ReconcileBudget::default()).unwrap();

    // Preserved drafts and focus on key 3.
    assert_eq!(plan.next_state.focus, Some(ControlKey(3)));
    assert_eq!(
        plan.next_state.states.get(&ControlKey(3)),
        Some(&ControlState::NumberDraft {
            raw: "12.5".into(),
            valid: true,
        })
    );
    assert_eq!(
        plan.next_state.states.get(&ControlKey(4)),
        Some(&ControlState::NumberDraft {
            raw: "3.5".into(),
            valid: true,
        })
    );

    // Label 2 removed, Button 5 props updated, Row 11 & advanced buttons inserted, Result 7 moved.
    assert!(plan.ops.contains(&ChangeOp::Remove { key: ControlKey(2) }));
    assert!(plan.ops.contains(&ChangeOp::UpdateProps {
        key: ControlKey(5),
        props: ControlProps::new("Add (+)", true, true),
    }));
    assert!(plan.ops.iter().any(|op| matches!(
        op,
        ChangeOp::Insert {
            key: ControlKey(8),
            kind: ControlKind::Button,
            ..
        }
    )));
    assert!(plan.ops.iter().any(|op| matches!(
        op,
        ChangeOp::Move {
            key: ControlKey(7),
            from_parent: Some(ControlKey(1)),
            to_parent: Some(ControlKey(11)),
            ..
        }
    )));
    // Focus did not change, so no SetFocus op should be emitted.
    assert!(
        !plan
            .ops
            .iter()
            .any(|op| matches!(op, ChangeOp::SetFocus { .. }))
    );

    // Reconciling identical scenes produces zero ops.
    let noop = reconcile(
        &advanced,
        &advanced,
        &plan.next_state,
        ReconcileBudget::default(),
    )
    .unwrap();
    assert!(noop.ops.is_empty());
    assert_eq!(noop.next_state, plan.next_state);

    // Switching back from advanced to simple preserves drafts and focus,
    // and exercises Column + ToggleChecked state preservation.
    let mut adv_states = plan.next_state.states.clone();
    adv_states.insert(ControlKey(10), ControlState::ToggleChecked(true));
    let adv_runtime = RuntimeState {
        states: adv_states,
        focus: plan.next_state.focus,
    };
    let back = reconcile(&advanced, &simple, &adv_runtime, ReconcileBudget::default()).unwrap();
    assert_eq!(back.next_state.focus, Some(ControlKey(3)));
    assert_eq!(
        back.next_state.states.get(&ControlKey(3)),
        plan.next_state.states.get(&ControlKey(3))
    );
    // Toggle 10 was removed in simple, so its state is dropped.
    assert!(!back.next_state.states.contains_key(&ControlKey(10)));

    // Verify Column container and ToggleChecked preservation across updates.
    let col_prev = Scene::new(
        vec![
            node(1, None, ControlKind::Column, "Col"),
            node(2, Some(1), ControlKind::Toggle, "Opt"),
        ],
        Some(ControlKey(2)),
    );
    let col_next = Scene::new(
        vec![
            node(1, None, ControlKind::Column, "Col Updated"),
            node(2, Some(1), ControlKind::Toggle, "Opt"),
        ],
        None,
    );
    let mut toggle_states = BTreeMap::new();
    toggle_states.insert(ControlKey(2), ControlState::ToggleChecked(true));
    let toggle_plan = reconcile(
        &col_prev,
        &col_next,
        &RuntimeState {
            states: toggle_states,
            focus: Some(ControlKey(2)),
        },
        ReconcileBudget::default(),
    )
    .unwrap();
    assert_eq!(
        toggle_plan.next_state.states.get(&ControlKey(2)),
        Some(&ControlState::ToggleChecked(true))
    );
    assert_eq!(toggle_plan.next_state.focus, Some(ControlKey(2)));
}

#[test]
fn lis_minimizes_sibling_moves_and_is_deterministic() {
    let prev = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Root"),
            node(2, Some(1), ControlKind::Button, "A"),
            node(3, Some(1), ControlKind::Button, "B"),
            node(4, Some(1), ControlKind::Button, "C"),
            node(5, Some(1), ControlKind::Button, "D"),
        ],
        None,
    );
    // Rotate D to front: [A, B, C, D] -> [D, A, B, C]
    let next = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Root"),
            node(5, Some(1), ControlKind::Button, "D"),
            node(2, Some(1), ControlKind::Button, "A"),
            node(3, Some(1), ControlKind::Button, "B"),
            node(4, Some(1), ControlKind::Button, "C"),
        ],
        None,
    );

    let runtime = RuntimeState::default();
    let plan1 = reconcile(&prev, &next, &runtime, ReconcileBudget::default()).unwrap();
    let plan2 = reconcile(&prev, &next, &runtime, ReconcileBudget::default()).unwrap();
    assert_eq!(plan1, plan2);
    assert_eq!(
        plan1.ops,
        vec![ChangeOp::Move {
            key: ControlKey(5),
            from_parent: Some(ControlKey(1)),
            from_index: 3,
            to_parent: Some(ControlKey(1)),
            to_index: 0,
        }]
    );
}

#[test]
fn complex_sibling_reorder_produces_valid_plan() {
    let prev = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Root"),
            node(10, Some(1), ControlKind::Button, "X"),
            node(11, Some(1), ControlKind::Button, "Y"),
            node(12, Some(1), ControlKind::Button, "A"),
            node(13, Some(1), ControlKind::Button, "B"),
        ],
        None,
    );
    // [X, Y, A, B] -> [A, X, B, Y]
    let next = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Root"),
            node(12, Some(1), ControlKind::Button, "A"),
            node(10, Some(1), ControlKind::Button, "X"),
            node(13, Some(1), ControlKind::Button, "B"),
            node(11, Some(1), ControlKind::Button, "Y"),
        ],
        None,
    );
    let plan = reconcile(
        &prev,
        &next,
        &RuntimeState::default(),
        ReconcileBudget::default(),
    )
    .unwrap();
    let move_count = plan
        .ops
        .iter()
        .filter(|op| matches!(op, ChangeOp::Move { .. }))
        .count();
    assert_eq!(move_count, 2);
}

#[test]
fn control_type_change_resets_incompatible_state_and_updates_focus() {
    let prev = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Root"),
            node(2, Some(1), ControlKind::TextBox, "Input"),
        ],
        None,
    );
    // Replace TextBox with non-focusable TextOutput.
    let next = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Root"),
            node(2, Some(1), ControlKind::TextOutput, "Readout"),
        ],
        None,
    );

    let mut states = BTreeMap::new();
    states.insert(ControlKey(2), ControlState::TextDraft("hello".into()));
    let runtime = RuntimeState {
        states,
        focus: Some(ControlKey(2)),
    };

    let plan = reconcile(&prev, &next, &runtime, ReconcileBudget::default()).unwrap();
    assert_eq!(plan.next_state.focus, None);
    assert!(!plan.next_state.states.contains_key(&ControlKey(2)));
    assert!(plan.ops.contains(&ChangeOp::ReplaceKind {
        key: ControlKey(2),
        from: ControlKind::TextBox,
        to: ControlKind::TextOutput,
        preserved_state: false,
    }));
    assert!(plan.ops.contains(&ChangeOp::SetFocus {
        from: Some(ControlKey(2)),
        to: None,
    }));
}

#[test]
fn rejects_duplicate_keys_invalid_parents_multiple_roots_and_cycles() {
    let valid = Scene::new(vec![node(1, None, ControlKind::Panel, "Root")], None);
    let rt = RuntimeState::default();
    let budget = ReconcileBudget::default();

    // Empty scene
    let empty = Scene::new(vec![], None);
    assert_eq!(
        reconcile(&empty, &valid, &rt, budget),
        Err(ReconcileError::EmptyScene)
    );

    // Duplicate key
    let dup = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Root"),
            node(2, Some(1), ControlKind::Button, "A"),
            node(2, Some(1), ControlKind::Button, "B"),
        ],
        None,
    );
    assert_eq!(
        reconcile(&valid, &dup, &rt, budget),
        Err(ReconcileError::DuplicateKey(ControlKey(2)))
    );

    // Missing parent
    let missing = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Root"),
            node(2, Some(99), ControlKind::Button, "Orphan"),
        ],
        None,
    );
    assert_eq!(
        reconcile(&valid, &missing, &rt, budget),
        Err(ReconcileError::MissingParent {
            key: ControlKey(2),
            parent: ControlKey(99),
        })
    );

    // Multiple roots
    let multi_root = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Root1"),
            node(2, None, ControlKind::Panel, "Root2"),
        ],
        None,
    );
    assert_eq!(
        reconcile(&valid, &multi_root, &rt, budget),
        Err(ReconcileError::MultipleRoots {
            first: ControlKey(1),
            extra: ControlKey(2),
        })
    );

    // Self cycle
    let self_cycle = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Root"),
            node(2, Some(2), ControlKind::Panel, "Self"),
        ],
        None,
    );
    assert_eq!(
        reconcile(&valid, &self_cycle, &rt, budget),
        Err(ReconcileError::CycleDetected(ControlKey(2)))
    );

    // Two-node cycle detached from root
    let two_cycle = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Root"),
            node(2, Some(3), ControlKind::Panel, "A"),
            node(3, Some(2), ControlKind::Panel, "B"),
        ],
        None,
    );
    assert_eq!(
        reconcile(&valid, &two_cycle, &rt, budget),
        Err(ReconcileError::CycleDetected(ControlKey(2)))
    );

    // Invalid and non-focusable focus targets
    let bad_focus = Scene::new(
        vec![node(1, None, ControlKind::Panel, "Root")],
        Some(ControlKey(42)),
    );
    assert_eq!(
        reconcile(&valid, &bad_focus, &rt, budget),
        Err(ReconcileError::InvalidFocusTarget(ControlKey(42)))
    );

    let non_focusable = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Root"),
            node(2, Some(1), ControlKind::Label, "Title"),
        ],
        Some(ControlKey(2)),
    );
    assert_eq!(
        reconcile(&valid, &non_focusable, &rt, budget),
        Err(ReconcileError::NonFocusableTarget(ControlKey(2)))
    );
}

#[test]
fn enforces_exact_node_depth_operation_and_work_budget_boundaries() {
    let rt = RuntimeState::default();

    // Depth boundary: chain of 4 nodes has 1-based depth 4.
    let chain4 = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "D1"),
            node(2, Some(1), ControlKind::Panel, "D2"),
            node(3, Some(2), ControlKind::Panel, "D3"),
            node(4, Some(3), ControlKind::Button, "D4"),
        ],
        None,
    );
    let exact_depth = ReconcileBudget {
        max_nodes: 4,
        max_depth: 4,
        ..ReconcileBudget::default()
    };
    let ok_plan = reconcile(&chain4, &chain4, &rt, exact_depth).unwrap();

    // Exact node limit exceeded by 1
    let too_few_nodes = ReconcileBudget {
        max_nodes: 3,
        ..exact_depth
    };
    assert_eq!(
        reconcile(&chain4, &chain4, &rt, too_few_nodes),
        Err(ReconcileError::NodeLimitExceeded {
            count: 4,
            max_nodes: 3,
        })
    );

    // Exact depth limit exceeded by 1
    let too_shallow = ReconcileBudget {
        max_depth: 3,
        ..exact_depth
    };
    assert_eq!(
        reconcile(&chain4, &chain4, &rt, too_shallow),
        Err(ReconcileError::DepthLimitExceeded {
            key: ControlKey(4),
            depth: 4,
            max_depth: 3,
        })
    );

    // Exact work budget boundary
    let exact_work = ReconcileBudget {
        max_work: ok_plan.work_used,
        ..exact_depth
    };
    assert!(reconcile(&chain4, &chain4, &rt, exact_work).is_ok());

    let one_less_work = ReconcileBudget {
        max_work: ok_plan.work_used - 1,
        ..exact_depth
    };
    assert!(matches!(
        reconcile(&chain4, &chain4, &rt, one_less_work),
        Err(ReconcileError::WorkBudgetExceeded { .. })
    ));

    // Exact operation budget boundary
    let root_only = Scene::new(vec![node(1, None, ControlKind::Panel, "Root")], None);
    let three_nodes = Scene::new(
        vec![
            node(1, None, ControlKind::Panel, "Root"),
            node(2, Some(1), ControlKind::Button, "A"),
            node(3, Some(1), ControlKind::Button, "B"),
        ],
        None,
    );
    let exact_ops = ReconcileBudget {
        max_operations: 2,
        ..ReconcileBudget::default()
    };
    let two_op_plan = reconcile(&root_only, &three_nodes, &rt, exact_ops).unwrap();
    assert_eq!(two_op_plan.ops.len(), 2);

    let one_op_budget = ReconcileBudget {
        max_operations: 1,
        ..ReconcileBudget::default()
    };
    assert_eq!(
        reconcile(&root_only, &three_nodes, &rt, one_op_budget),
        Err(ReconcileError::OperationBudgetExceeded {
            count: 2,
            max_operations: 1,
        })
    );
}
