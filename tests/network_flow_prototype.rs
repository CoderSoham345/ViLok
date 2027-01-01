#![forbid(unsafe_code)]

#[path = "../src/network_flow_prototype.rs"]
mod network_flow_prototype;

use network_flow_prototype::{EdgeId, FlowEdge, FlowError, FlowLimits, NodeId, solve_max_flow};
use std::collections::BTreeMap;

fn edge(id: u32, from: u32, to: u32, capacity: u64) -> FlowEdge {
    FlowEdge {
        id: EdgeId(id),
        from: NodeId(from),
        to: NodeId(to),
        capacity,
    }
}

fn assert_flow_invariants(
    source: NodeId,
    sink: NodeId,
    result: &network_flow_prototype::FlowResult,
) {
    let mut net: BTreeMap<NodeId, i128> = BTreeMap::new();
    for ef in &result.edge_flows {
        assert!(ef.flow <= ef.capacity, "edge {:?} exceeded capacity", ef.id);
        *net.entry(ef.from).or_insert(0) -= i128::from(ef.flow);
        *net.entry(ef.to).or_insert(0) += i128::from(ef.flow);
    }
    for (node, balance) in net {
        if node == source {
            assert_eq!(balance, -i128::from(result.max_flow));
        } else if node == sink {
            assert_eq!(balance, i128::from(result.max_flow));
        } else {
            assert_eq!(balance, 0, "flow conservation violated at {:?}", node);
        }
    }
    assert_eq!(result.max_flow, result.min_cut_capacity);
}

#[test]
fn diamond_graph_conservation_capacity_min_cut_and_immutability() {
    let edges = vec![
        edge(1, 0, 1, 10),
        edge(2, 0, 2, 5),
        edge(3, 1, 2, 15),
        edge(4, 1, 3, 4),
        edge(5, 2, 3, 10),
    ];
    let original = edges.clone();

    let res = solve_max_flow(NodeId(0), NodeId(3), &edges, &FlowLimits::default()).unwrap();
    assert_eq!(res.max_flow, 14);
    assert_eq!(res.min_cut_capacity, 14);
    assert!(res.min_cut_s.contains(&NodeId(0)));
    assert!(!res.min_cut_s.contains(&NodeId(3)));
    assert!(res.augmentations > 0);
    assert!(res.bfs_work > 0);
    assert_flow_invariants(NodeId(0), NodeId(3), &res);
    assert_eq!(edges, original);
}

#[test]
fn parallel_edges_are_additive_and_deterministic() {
    let edges = vec![edge(10, 0, 1, 3), edge(20, 0, 1, 7), edge(30, 1, 2, 6)];
    let res = solve_max_flow(NodeId(0), NodeId(2), &edges, &FlowLimits::default()).unwrap();
    assert_eq!(res.max_flow, 6);
    assert_flow_invariants(NodeId(0), NodeId(2), &res);
    // EdgeId(10) comes before EdgeId(20), so it saturates first.
    assert_eq!(res.edge_flows[0].flow, 3);
    assert_eq!(res.edge_flows[1].flow, 3);
    assert_eq!(res.edge_flows[2].flow, 6);
}

#[test]
fn disconnected_graph_and_zero_capacity_edges() {
    let disconnected = vec![edge(1, 0, 1, 5), edge(2, 2, 3, 5)];
    let res = solve_max_flow(NodeId(0), NodeId(3), &disconnected, &FlowLimits::default()).unwrap();
    assert_eq!(res.max_flow, 0);
    assert_eq!(res.min_cut_capacity, 0);
    assert_flow_invariants(NodeId(0), NodeId(3), &res);

    let zero_cap = vec![edge(1, 0, 1, 0)];
    let res_zero = solve_max_flow(NodeId(0), NodeId(1), &zero_cap, &FlowLimits::default()).unwrap();
    assert_eq!(res_zero.max_flow, 0);
    assert_eq!(res_zero.min_cut_capacity, 0);
    assert_flow_invariants(NodeId(0), NodeId(1), &res_zero);
}

#[test]
fn rejects_source_eq_sink_duplicate_edge_id_and_limits() {
    assert_eq!(
        solve_max_flow(NodeId(1), NodeId(1), &[], &FlowLimits::default()),
        Err(FlowError::SourceEqualsSink(NodeId(1)))
    );

    let dup = vec![edge(7, 0, 1, 5), edge(7, 0, 1, 3)];
    assert_eq!(
        solve_max_flow(NodeId(0), NodeId(1), &dup, &FlowLimits::default()),
        Err(FlowError::DuplicateEdgeId(EdgeId(7)))
    );

    let chain = vec![edge(1, 0, 1, 5), edge(2, 1, 2, 5)];
    assert_eq!(
        solve_max_flow(
            NodeId(0),
            NodeId(2),
            &chain,
            &FlowLimits {
                max_nodes: 2,
                ..FlowLimits::default()
            }
        ),
        Err(FlowError::NodeLimitExceeded { max_nodes: 2 })
    );
    assert_eq!(
        solve_max_flow(
            NodeId(0),
            NodeId(2),
            &chain,
            &FlowLimits {
                max_edges: 1,
                ..FlowLimits::default()
            }
        ),
        Err(FlowError::EdgeLimitExceeded { max_edges: 1 })
    );
    assert_eq!(
        solve_max_flow(
            NodeId(0),
            NodeId(2),
            &chain,
            &FlowLimits {
                max_augmentations: 0,
                ..FlowLimits::default()
            }
        ),
        Err(FlowError::AugmentationLimitExceeded {
            max_augmentations: 0
        })
    );
    assert_eq!(
        solve_max_flow(
            NodeId(0),
            NodeId(2),
            &chain,
            &FlowLimits {
                max_bfs_work: 1,
                ..FlowLimits::default()
            }
        ),
        Err(FlowError::WorkLimitExceeded { max_bfs_work: 1 })
    );
}
