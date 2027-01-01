#![forbid(unsafe_code)]

#[path = "../src/topo_order_prototype.rs"]
mod topo_order_prototype;

use topo_order_prototype::{DirectedGraph, Error, Limits};

fn limits() -> Limits {
    Limits {
        nodes: 16,
        arcs: 32,
        work: 4096,
        output: 16,
    }
}

#[test]
fn orders_synthetic_project_dependencies_with_declaration_tie_breaking() {
    // Synthetic local project targets:
    // 10=core, 20=docs, 30=api, 40=cli, 50=bench (isolated)
    let graph = DirectedGraph::new(
        &[10, 20, 30, 40, 50],
        &[(10, 30), (10, 20), (30, 40)],
        limits(),
    )
    .unwrap();

    assert_eq!(graph.vertex_count(), 5);
    assert_eq!(graph.edge_count(), 3);
    // Initial ready set is [10, 50]; 10 precedes 50.
    // After 10, ready set is [20, 30, 50]; 20, then 30 unlocks 40 (before 50).
    assert_eq!(graph.topological_order(), Ok(vec![10, 20, 30, 40, 50]));
}

#[test]
fn handles_diamond_and_isolated_and_empty_graphs() {
    let diamond = DirectedGraph::new(
        &[1, 3, 2, 4],
        &[(1, 2), (1, 3), (2, 4), (3, 4)],
        limits(),
    )
    .unwrap();
    // 3 was declared before 2, so after 1, 3 must precede 2.
    assert_eq!(diamond.topological_order(), Ok(vec![1, 3, 2, 4]));

    let isolated = DirectedGraph::new(&[9, 4, 7], &[], limits()).unwrap();
    assert_eq!(isolated.topological_order(), Ok(vec![9, 4, 7]));

    let empty = DirectedGraph::new(&[], &[], limits()).unwrap();
    assert_eq!(empty.topological_order(), Ok(vec![]));
}

#[test]
fn reports_cycles_explicitly_without_recursion() {
    let two_cycle = DirectedGraph::new(&[10, 20, 30], &[(10, 20), (20, 10)], limits()).unwrap();
    assert_eq!(two_cycle.topological_order(), Err(Error::Cycle(vec![10, 20])));

    let with_prefix = DirectedGraph::new(
        &[1, 2, 3, 4],
        &[(1, 2), (2, 3), (3, 4), (4, 2)],
        limits(),
    )
    .unwrap();
    // Vertex 1 can be emitted; vertices 2, 3, 4 remain blocked in declaration order.
    assert_eq!(
        with_prefix.topological_order(),
        Err(Error::Cycle(vec![2, 3, 4]))
    );
}

#[test]
fn rejects_invalid_vertices_duplicates_and_self_loops() {
    assert_eq!(
        DirectedGraph::new(&[1, 1], &[], limits()).err(),
        Some(Error::DuplicateNode)
    );
    assert_eq!(
        DirectedGraph::new(&[1, 2], &[(1, 99)], limits()).err(),
        Some(Error::UnknownNode)
    );
    assert_eq!(
        DirectedGraph::new(&[1, 2], &[(1, 2), (1, 2)], limits()).err(),
        Some(Error::DuplicateEdge)
    );
    assert_eq!(
        DirectedGraph::new(&[1, 2], &[(2, 2)], limits()).err(),
        Some(Error::SelfLoop(2))
    );
}

#[test]
fn enforces_node_arc_work_and_output_limits() {
    assert_eq!(
        DirectedGraph::new(
            &[1, 2],
            &[],
            Limits {
                nodes: 1,
                ..limits()
            }
        )
        .err(),
        Some(Error::Limit)
    );
    assert_eq!(
        DirectedGraph::new(
            &[1, 2],
            &[(1, 2)],
            Limits {
                arcs: 0,
                ..limits()
            }
        )
        .err(),
        Some(Error::Limit)
    );
    assert_eq!(
        DirectedGraph::new(
            &[1, 2],
            &[(1, 2)],
            Limits {
                work: 1,
                ..limits()
            }
        )
        .err(),
        Some(Error::Limit)
    );

    let graph = DirectedGraph::new(
        &[1, 2],
        &[(1, 2)],
        Limits {
            output: 1,
            ..limits()
        },
    )
    .unwrap();
    assert_eq!(graph.topological_order(), Err(Error::Limit));
}
