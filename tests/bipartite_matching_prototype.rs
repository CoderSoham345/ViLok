#![forbid(unsafe_code)]

#[path = "../src/bipartite_matching_prototype.rs"]
mod bipartite_matching_prototype;

use bipartite_matching_prototype::{
    MatchingError, MatchingLimits, MatchingResult, max_bipartite_matching,
};
use std::collections::BTreeSet;

fn assert_matching_consistent(
    left: &[&str],
    right: &[&str],
    edges: &[(&str, &str)],
    result: &MatchingResult,
) {
    let edge_set: BTreeSet<(&str, &str)> = edges.iter().copied().collect();
    let mut seen_left = BTreeSet::new();
    let mut seen_right = BTreeSet::new();

    for (u, v) in &result.pairs {
        assert!(
            edge_set.contains(&(u.as_str(), v.as_str())),
            "matched pair ({u}, {v}) is not a candidate edge"
        );
        assert!(seen_left.insert(u.as_str()), "duplicate matched left {u}");
        assert!(seen_right.insert(v.as_str()), "duplicate matched right {v}");
    }

    for u in &result.unmatched_left {
        assert!(!seen_left.contains(u.as_str()));
        assert!(seen_left.insert(u.as_str()));
    }
    for v in &result.unmatched_right {
        assert!(!seen_right.contains(v.as_str()));
        assert!(seen_right.insert(v.as_str()));
    }

    assert_eq!(seen_left.len(), left.len());
    assert_eq!(seen_right.len(), right.len());
}

#[test]
fn disconnected_vertices_and_empty_inputs() {
    let limits = MatchingLimits::default();
    let empty = max_bipartite_matching(&[], &[], &[], limits).unwrap();
    assert!(empty.pairs.is_empty());

    let left = ["L1", "L2", "L3"];
    let right = ["R1", "R2", "R3"];
    let edges = [("L1", "R2")];
    let res = max_bipartite_matching(&left, &right, &edges, limits).unwrap();
    assert_eq!(res.pairs, vec![("L1".to_string(), "R2".to_string())]);
    assert_eq!(res.unmatched_left, vec!["L2".to_string(), "L3".to_string()]);
    assert_eq!(
        res.unmatched_right,
        vec!["R1".to_string(), "R3".to_string()]
    );
    assert_matching_consistent(&left, &right, &edges, &res);
}

#[test]
fn duplicate_edges_do_not_corrupt_matching_or_cardinality() {
    let limits = MatchingLimits::default();
    let left = ["L1", "L2"];
    let right = ["R1", "R2"];
    let edges = [
        ("L1", "R1"),
        ("L1", "R1"),
        ("L1", "R2"),
        ("L2", "R1"),
        ("L2", "R1"),
    ];
    let res = max_bipartite_matching(&left, &right, &edges, limits).unwrap();
    assert_eq!(res.pairs.len(), 2);
    assert_matching_consistent(&left, &right, &edges, &res);
}

#[test]
fn multiple_optimal_matches_follow_deterministic_tie_policy() {
    let limits = MatchingLimits::default();
    let left = ["A", "B"];
    let right = ["X", "Y"];
    // Complete 2x2 bipartite graph has two optimal matchings: {(A,X),(B,Y)} and {(A,Y),(B,X)}.
    // Even if edges are supplied in reverse order, canonical right-index ordering picks (A,X), (B,Y).
    let edges = [("B", "Y"), ("B", "X"), ("A", "Y"), ("A", "X")];
    let res = max_bipartite_matching(&left, &right, &edges, limits).unwrap();
    assert_eq!(
        res.pairs,
        vec![
            ("A".to_string(), "X".to_string()),
            ("B".to_string(), "Y".to_string()),
        ]
    );
    assert_matching_consistent(&left, &right, &edges, &res);
}

#[test]
fn augmenting_path_finds_maximum_cardinality() {
    let limits = MatchingLimits::default();
    let left = ["L1", "L2", "L3"];
    let right = ["R1", "R2", "R3"];
    // L1 can take R1 or R2, L2 only R1, L3 only R2/R3: greedy would fail if L1 took R1 without augmenting.
    let edges = [
        ("L1", "R1"),
        ("L1", "R2"),
        ("L2", "R1"),
        ("L3", "R2"),
        ("L3", "R3"),
    ];
    let res = max_bipartite_matching(&left, &right, &edges, limits).unwrap();
    assert_eq!(res.pairs.len(), 3);
    assert_matching_consistent(&left, &right, &edges, &res);
}

#[test]
fn rejects_invalid_cross_partition_edges_and_duplicates() {
    let limits = MatchingLimits::default();
    let left = ["L1", "L2"];
    let right = ["R1", "R2"];

    // Reversed (right -> left)
    assert!(matches!(
        max_bipartite_matching(&left, &right, &[("R1", "L1")], limits).unwrap_err(),
        MatchingError::InvalidCrossPartitionEdge { index: 0, .. }
    ));
    // Same-partition (left -> left)
    assert!(matches!(
        max_bipartite_matching(&left, &right, &[("L1", "L2")], limits).unwrap_err(),
        MatchingError::InvalidCrossPartitionEdge { index: 0, .. }
    ));
    // Unknown vertex
    assert!(matches!(
        max_bipartite_matching(&left, &right, &[("L1", "R99")], limits).unwrap_err(),
        MatchingError::InvalidCrossPartitionEdge { index: 0, .. }
    ));
    // Duplicate left/right & overlapping partition
    assert_eq!(
        max_bipartite_matching(&["L1", "L1"], &right, &[], limits).unwrap_err(),
        MatchingError::DuplicateLeftVertex {
            name: "L1".to_string()
        }
    );
    assert_eq!(
        max_bipartite_matching(&left, &["R1", "R1"], &[], limits).unwrap_err(),
        MatchingError::DuplicateRightVertex {
            name: "R1".to_string()
        }
    );
    assert_eq!(
        max_bipartite_matching(&["X"], &["X"], &[], limits).unwrap_err(),
        MatchingError::OverlappingPartitionVertex {
            name: "X".to_string()
        }
    );
}

#[test]
fn enforces_vertex_edge_and_work_bounds() {
    let left = ["L1", "L2", "L3"];
    let right = ["R1", "R2", "R3"];
    let edges = [("L1", "R1"), ("L2", "R2"), ("L3", "R3")];

    assert_eq!(
        max_bipartite_matching(
            &left,
            &right,
            &edges,
            MatchingLimits {
                max_vertices_per_side: 2,
                ..MatchingLimits::default()
            }
        )
        .unwrap_err(),
        MatchingError::TooManyVertices {
            side: "left",
            len: 3,
            max: 2
        }
    );

    assert_eq!(
        max_bipartite_matching(
            &left,
            &right,
            &edges,
            MatchingLimits {
                max_edges: 2,
                ..MatchingLimits::default()
            }
        )
        .unwrap_err(),
        MatchingError::TooManyEdges { len: 3, max: 2 }
    );

    assert_eq!(
        max_bipartite_matching(
            &left,
            &right,
            &edges,
            MatchingLimits {
                max_work: 5,
                ..MatchingLimits::default()
            }
        )
        .unwrap_err(),
        MatchingError::WorkLimitExceeded { max: 5 }
    );
}
