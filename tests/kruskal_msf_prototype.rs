#![forbid(unsafe_code)]
#[path = "../src/kruskal_msf_prototype.rs"]
mod kruskal_msf_prototype;

use kruskal_msf_prototype::{ComponentTree, Error, ForestEdge, Limits, minimum_spanning_forest};
use vilok::decimal;
use vilok::decimal::Decimal;

fn d(s: &str) -> Decimal {
    Decimal::parse(s).unwrap()
}

fn default_limits() -> Limits {
    Limits {
        nodes: 16,
        arcs: 64,
        work: 8192,
        output: 16,
    }
}

#[test]
fn empty_graph_returns_empty_forest() {
    let forest = minimum_spanning_forest(&[], &[], default_limits()).unwrap();
    assert!(forest.edges.is_empty());
    assert_eq!(forest.total_weight, Decimal::ZERO);
    assert!(forest.components.is_empty());
    assert!(forest.isolated_vertices.is_empty());
    assert_eq!(forest.component_count(), 0);
    assert!(forest.is_spanning_tree());
}

#[test]
fn single_vertex_is_preserved_as_isolated_component() {
    let forest = minimum_spanning_forest(&[42], &[], default_limits()).unwrap();
    assert!(forest.edges.is_empty());
    assert_eq!(forest.total_weight, Decimal::ZERO);
    assert_eq!(forest.isolated_vertices, vec![42]);
    assert_eq!(forest.component_count(), 1);
    assert!(forest.is_spanning_tree());
    assert_eq!(
        forest.components,
        vec![ComponentTree {
            vertices: vec![42],
            edges: vec![],
            total_weight: Decimal::ZERO,
        }]
    );
}

#[test]
fn deterministic_tie_breaking_uses_input_edge_order() {
    // Triangle with three equal-weight edges: Kruskal must pick the first two in input order.
    let forest = minimum_spanning_forest(
        &[10, 20, 30],
        &[
            (20, 30, d("1.25")),
            (10, 30, d("1.25")),
            (10, 20, d("1.25")),
        ],
        default_limits(),
    )
    .unwrap();

    assert_eq!(
        forest.edges,
        vec![
            ForestEdge {
                from: 20,
                to: 30,
                weight: d("1.25"),
            },
            ForestEdge {
                from: 10,
                to: 30,
                weight: d("1.25"),
            },
        ]
    );
    assert_eq!(forest.total_weight, d("2.50"));
    assert_eq!(forest.component_count(), 1);
    assert!(forest.is_spanning_tree());
    assert!(forest.isolated_vertices.is_empty());

    // Reordering input edges deterministically changes which equal-weight edges are chosen.
    let reordered = minimum_spanning_forest(
        &[10, 20, 30],
        &[
            (10, 20, d("1.25")),
            (10, 30, d("1.25")),
            (20, 30, d("1.25")),
        ],
        default_limits(),
    )
    .unwrap();
    assert_eq!(
        reordered.edges,
        vec![
            ForestEdge {
                from: 10,
                to: 20,
                weight: d("1.25"),
            },
            ForestEdge {
                from: 10,
                to: 30,
                weight: d("1.25"),
            },
        ]
    );
}

#[test]
fn disconnected_components_and_isolated_vertices_are_distinguished() {
    let forest = minimum_spanning_forest(
        &[1, 2, 3, 4, 5, 6],
        &[
            (1, 2, d("3.5")),
            (2, 3, d("1.5")),
            (1, 3, d("2.0")),
            (4, 5, d("4.25")),
        ],
        default_limits(),
    )
    .unwrap();

    assert!(!forest.is_spanning_tree());
    assert_eq!(forest.component_count(), 3);
    assert_eq!(forest.isolated_vertices, vec![6]);
    assert_eq!(forest.total_weight, d("7.75"));
    assert_eq!(
        forest.edges,
        vec![
            ForestEdge {
                from: 2,
                to: 3,
                weight: d("1.5"),
            },
            ForestEdge {
                from: 1,
                to: 3,
                weight: d("2.0"),
            },
            ForestEdge {
                from: 4,
                to: 5,
                weight: d("4.25"),
            },
        ]
    );
    assert_eq!(
        forest.components,
        vec![
            ComponentTree {
                vertices: vec![1, 2, 3],
                edges: vec![
                    ForestEdge {
                        from: 2,
                        to: 3,
                        weight: d("1.5"),
                    },
                    ForestEdge {
                        from: 1,
                        to: 3,
                        weight: d("2.0"),
                    },
                ],
                total_weight: d("3.5"),
            },
            ComponentTree {
                vertices: vec![4, 5],
                edges: vec![ForestEdge {
                    from: 4,
                    to: 5,
                    weight: d("4.25"),
                }],
                total_weight: d("4.25"),
            },
            ComponentTree {
                vertices: vec![6],
                edges: vec![],
                total_weight: Decimal::ZERO,
            },
        ]
    );
}

#[test]
fn zero_weight_edges_and_self_loops_are_handled_correctly() {
    let forest = minimum_spanning_forest(
        &[1, 2, 3, 4],
        &[
            (1, 1, d("0")),
            (2, 2, d("999")),
            (4, 4, d("5")),
            (1, 2, d("0")),
            (2, 3, d("0")),
            (1, 3, d("1")),
        ],
        default_limits(),
    )
    .unwrap();

    assert_eq!(
        forest.edges,
        vec![
            ForestEdge {
                from: 1,
                to: 2,
                weight: d("0"),
            },
            ForestEdge {
                from: 2,
                to: 3,
                weight: d("0"),
            },
        ]
    );
    assert_eq!(forest.total_weight, Decimal::ZERO);
    assert_eq!(forest.component_count(), 2);
    assert!(!forest.is_spanning_tree());
    assert_eq!(forest.isolated_vertices, vec![4]);
}

#[test]
fn rejects_invalid_graphs() {
    assert_eq!(
        minimum_spanning_forest(&[1, 1], &[], default_limits()),
        Err(Error::DuplicateNode)
    );
    assert_eq!(
        minimum_spanning_forest(&[1, 2], &[(1, 3, d("1"))], default_limits()),
        Err(Error::UnknownNode)
    );
    assert_eq!(
        minimum_spanning_forest(&[1, 2], &[(1, 2, d("-0.01"))], default_limits()),
        Err(Error::NegativeWeight)
    );
    assert_eq!(
        minimum_spanning_forest(&[1, 2], &[(1, 2, d("1")), (2, 1, d("2"))], default_limits()),
        Err(Error::DuplicateEdge)
    );
    assert_eq!(
        minimum_spanning_forest(&[1, 2], &[(1, 1, d("0")), (1, 1, d("1"))], default_limits()),
        Err(Error::DuplicateEdge)
    );
}

#[test]
fn detects_exact_decimal_weight_overflow() {
    let big = d("9223372036854775807");
    let res = minimum_spanning_forest(&[1, 2, 3], &[(1, 2, big), (2, 3, big)], default_limits());
    assert_eq!(res, Err(Error::Overflow));
}

#[test]
fn enforces_tiny_budgets_and_bounds() {
    let nodes = [1, 2, 3];
    let edges = [(1, 2, d("1")), (2, 3, d("2"))];

    for work in [0, 1, 2, 5, 10] {
        let tiny = Limits {
            work,
            ..default_limits()
        };
        assert_eq!(
            minimum_spanning_forest(&nodes, &edges, tiny),
            Err(Error::Limit)
        );
    }

    assert_eq!(
        minimum_spanning_forest(
            &nodes,
            &edges,
            Limits {
                nodes: 2,
                ..default_limits()
            }
        ),
        Err(Error::Limit)
    );
    assert_eq!(
        minimum_spanning_forest(
            &nodes,
            &edges,
            Limits {
                arcs: 3,
                ..default_limits()
            }
        ),
        Err(Error::Limit)
    );
    assert_eq!(
        minimum_spanning_forest(
            &nodes,
            &edges,
            Limits {
                output: 1,
                ..default_limits()
            }
        ),
        Err(Error::Limit)
    );
}
