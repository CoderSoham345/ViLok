#![forbid(unsafe_code)]

#[path = "../src/tree_controls_prototype.rs"]
mod tree_controls_prototype;

use tree_controls_prototype::{NodeId, NodeSpec, TreeControl, TreeError, TreeKey, TreeLimits};

fn spec(id: u64, parent: Option<u64>, label: &str, expanded: bool) -> NodeSpec {
    NodeSpec {
        id: NodeId(id),
        parent: parent.map(NodeId),
        label: label.to_string(),
        expanded,
    }
}

#[test]
fn rejects_duplicate_ids_and_cycles() {
    let dup = vec![spec(1, None, "a", true), spec(1, None, "b", true)];
    assert_eq!(
        TreeControl::new(&dup, TreeLimits::default()),
        Err(TreeError::DuplicateNodeId(NodeId(1)))
    );

    let self_cycle = vec![spec(1, Some(1), "self", true)];
    assert_eq!(
        TreeControl::new(&self_cycle, TreeLimits::default()),
        Err(TreeError::CycleDetected(NodeId(1)))
    );

    let two_cycle = vec![spec(1, Some(2), "a", true), spec(2, Some(1), "b", true)];
    assert!(matches!(
        TreeControl::new(&two_cycle, TreeLimits::default()),
        Err(TreeError::CycleDetected(_))
    ));
}

#[test]
fn collapsed_descendants_excluded_from_visible_traversal() {
    let specs = vec![
        spec(1, None, "root", false),
        spec(2, Some(1), "child", true),
        spec(3, Some(2), "grandchild", true),
        spec(4, None, "sibling", true),
    ];
    let mut tree = TreeControl::new(&specs, TreeLimits::default()).unwrap();
    assert_eq!(tree.visible_order().unwrap(), vec![NodeId(1), NodeId(4)]);

    tree.set_expanded(NodeId(1), true).unwrap();
    assert_eq!(
        tree.visible_order().unwrap(),
        vec![NodeId(1), NodeId(2), NodeId(3), NodeId(4)]
    );
}

#[test]
fn keyboard_navigation_and_collapse_focus_recovery() {
    let specs = vec![
        spec(1, None, "root", false),
        spec(2, Some(1), "child-a", true),
        spec(3, Some(1), "child-b", true),
        spec(4, None, "other", true),
    ];
    let mut tree = TreeControl::new(&specs, TreeLimits::default()).unwrap();
    assert_eq!(tree.focused(), Some(NodeId(1)));

    // ArrowRight expands collapsed root first.
    assert_eq!(
        tree.handle_key(TreeKey::ArrowRight).unwrap(),
        Some(NodeId(1))
    );
    assert!(tree.is_expanded(NodeId(1)).unwrap());

    // Next ArrowRight enters first child.
    assert_eq!(
        tree.handle_key(TreeKey::ArrowRight).unwrap(),
        Some(NodeId(2))
    );
    assert_eq!(
        tree.handle_key(TreeKey::ArrowDown).unwrap(),
        Some(NodeId(3))
    );
    assert_eq!(tree.label(NodeId(3)), Some("child-b"));
    assert_eq!(tree.handle_key(TreeKey::ArrowUp).unwrap(), Some(NodeId(2)));
    assert_eq!(
        tree.handle_key(TreeKey::ArrowLeft).unwrap(),
        Some(NodeId(1))
    );
    assert_eq!(tree.handle_key(TreeKey::End).unwrap(), Some(NodeId(4)));
    assert_eq!(tree.handle_key(TreeKey::Home).unwrap(), Some(NodeId(1)));

    // Collapsing an ancestor while a descendant is focused recovers focus to the ancestor.
    tree.select(NodeId(3)).unwrap();
    tree.set_expanded(NodeId(1), false).unwrap();
    assert_eq!(tree.focused(), Some(NodeId(1)));
    assert_eq!(tree.selected(), Some(NodeId(1)));
}

#[test]
fn removing_selected_node_recovers_focus_deterministically() {
    let specs = vec![
        spec(1, None, "root", true),
        spec(2, Some(1), "child-a", true),
        spec(3, Some(2), "grandchild", true),
        spec(4, None, "sibling", true),
    ];
    let mut tree = TreeControl::new(&specs, TreeLimits::default()).unwrap();
    tree.select(NodeId(3)).unwrap();

    tree.remove_subtree(NodeId(2)).unwrap();
    assert_eq!(tree.visible_order().unwrap(), vec![NodeId(1), NodeId(4)]);
    assert_eq!(tree.focused(), Some(NodeId(1)));
    assert_eq!(tree.selected(), Some(NodeId(1)));
}

#[test]
fn enforces_depth_size_and_work_limits() {
    let specs = vec![
        spec(1, None, "n1", true),
        spec(2, Some(1), "n2", true),
        spec(3, Some(2), "n3", true),
    ];
    assert_eq!(
        TreeControl::new(
            &specs,
            TreeLimits {
                max_nodes: 2,
                ..TreeLimits::default()
            }
        ),
        Err(TreeError::NodeLimitExceeded { max_nodes: 2 })
    );
    assert_eq!(
        TreeControl::new(
            &specs,
            TreeLimits {
                max_depth: 2,
                ..TreeLimits::default()
            }
        ),
        Err(TreeError::DepthLimitExceeded {
            node: NodeId(3),
            max_depth: 2
        })
    );
    assert_eq!(
        TreeControl::new(
            &specs,
            TreeLimits {
                max_work: 3,
                ..TreeLimits::default()
            }
        ),
        Err(TreeError::WorkLimitExceeded { max_work: 3 })
    );
}
