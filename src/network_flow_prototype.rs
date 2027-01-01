#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const DEFAULT_MAX_NODES: usize = 256;
pub const DEFAULT_MAX_EDGES: usize = 1024;
pub const DEFAULT_MAX_AUGMENTATIONS: usize = 4096;
pub const DEFAULT_MAX_BFS_WORK: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EdgeId(pub u32);

/// Immutable directed edge entry with exact nonnegative integer capacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlowEdge {
    pub id: EdgeId,
    pub from: NodeId,
    pub to: NodeId,
    pub capacity: u64,
}

/// Hard bounds to keep solver runtime and memory strictly bounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlowLimits {
    pub max_nodes: usize,
    pub max_edges: usize,
    pub max_augmentations: usize,
    pub max_bfs_work: usize,
}

impl Default for FlowLimits {
    fn default() -> Self {
        Self {
            max_nodes: DEFAULT_MAX_NODES,
            max_edges: DEFAULT_MAX_EDGES,
            max_augmentations: DEFAULT_MAX_AUGMENTATIONS,
            max_bfs_work: DEFAULT_MAX_BFS_WORK,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlowError {
    SourceEqualsSink(NodeId),
    DuplicateEdgeId(EdgeId),
    NodeLimitExceeded { max_nodes: usize },
    EdgeLimitExceeded { max_edges: usize },
    AugmentationLimitExceeded { max_augmentations: usize },
    WorkLimitExceeded { max_bfs_work: usize },
    CapacityOverflow,
}

/// Resulting per-edge flow attribution for one original edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeFlow {
    pub id: EdgeId,
    pub from: NodeId,
    pub to: NodeId,
    pub capacity: u64,
    pub flow: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowResult {
    pub max_flow: u64,
    pub edge_flows: Vec<EdgeFlow>,
    /// Reachable S-side partition from the source in the final residual graph.
    pub min_cut_s: BTreeSet<NodeId>,
    /// Exact sum of capacities of original edges crossing from `min_cut_s` to outside.
    pub min_cut_capacity: u64,
    pub augmentations: usize,
    pub bfs_work: usize,
}

#[derive(Debug, Clone)]
struct ResidualArc {
    to: usize,
    rev: usize,
    cap: u64,
    original_edge: Option<usize>,
    tie_key: (NodeId, EdgeId, bool),
}

/// Solves exact nonnegative-capacity directed max-flow over an immutable edge table
/// using deterministic Edmonds-Karp BFS shortest augmenting paths.
///
/// Parallel edges retain distinct `EdgeId` identities and contribute additive capacity.
pub fn solve_max_flow(
    source: NodeId,
    sink: NodeId,
    edges: &[FlowEdge],
    limits: &FlowLimits,
) -> Result<FlowResult, FlowError> {
    if source == sink {
        return Err(FlowError::SourceEqualsSink(source));
    }
    if edges.len() > limits.max_edges {
        return Err(FlowError::EdgeLimitExceeded {
            max_edges: limits.max_edges,
        });
    }

    let mut seen_edge_ids = BTreeSet::new();
    let mut node_set = BTreeSet::new();
    node_set.insert(source);
    node_set.insert(sink);
    for edge in edges {
        if !seen_edge_ids.insert(edge.id) {
            return Err(FlowError::DuplicateEdgeId(edge.id));
        }
        node_set.insert(edge.from);
        node_set.insert(edge.to);
    }

    if node_set.len() > limits.max_nodes {
        return Err(FlowError::NodeLimitExceeded {
            max_nodes: limits.max_nodes,
        });
    }

    let nodes: Vec<NodeId> = node_set.into_iter().collect();
    let node_index: BTreeMap<NodeId, usize> = nodes
        .iter()
        .copied()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    let src = node_index[&source];
    let dst = node_index[&sink];

    let mut adj: Vec<Vec<ResidualArc>> = vec![Vec::new(); nodes.len()];
    for (orig_idx, edge) in edges.iter().enumerate() {
        let u = node_index[&edge.from];
        let v = node_index[&edge.to];
        let fwd_idx = adj[u].len();
        let rev_idx = adj[v].len() + usize::from(u == v);
        adj[u].push(ResidualArc {
            to: v,
            rev: rev_idx,
            cap: edge.capacity,
            original_edge: Some(orig_idx),
            tie_key: (edge.to, edge.id, false),
        });
        adj[v].push(ResidualArc {
            to: u,
            rev: fwd_idx,
            cap: 0,
            original_edge: None,
            tie_key: (edge.from, edge.id, true),
        });
    }

    // Sort adjacency lists deterministically by (neighbor NodeId, EdgeId, is_reverse)
    // and repair reverse arc indices after sorting.
    let mut arc_lookup: BTreeMap<(usize, EdgeId, bool), (usize, usize)> = BTreeMap::new();
    for (u, arcs) in adj.iter_mut().enumerate() {
        arcs.sort_by_key(|a| a.tie_key);
        for (i, arc) in arcs.iter().enumerate() {
            arc_lookup.insert((u, arc.tie_key.1, arc.tie_key.2), (u, i));
        }
    }
    for (u, arcs) in adj.iter_mut().enumerate() {
        for arc in arcs.iter_mut() {
            let (_, rev_idx) = arc_lookup[&(arc.to, arc.tie_key.1, !arc.tie_key.2)];
            let _ = u;
            arc.rev = rev_idx;
        }
    }

    let mut max_flow: u64 = 0;
    let mut augmentations: usize = 0;
    let mut bfs_work: usize = 0;

    loop {
        let mut parent: Vec<Option<(usize, usize)>> = vec![None; nodes.len()];
        let mut visited = vec![false; nodes.len()];
        let mut queue = VecDeque::new();
        visited[src] = true;
        queue.push_back(src);

        while let Some(u) = queue.pop_front() {
            if u == dst {
                break;
            }
            for (arc_idx, arc) in adj[u].iter().enumerate() {
                bfs_work = bfs_work
                    .checked_add(1)
                    .ok_or(FlowError::WorkLimitExceeded {
                        max_bfs_work: limits.max_bfs_work,
                    })?;
                if bfs_work > limits.max_bfs_work {
                    return Err(FlowError::WorkLimitExceeded {
                        max_bfs_work: limits.max_bfs_work,
                    });
                }
                if arc.cap > 0 && !visited[arc.to] {
                    visited[arc.to] = true;
                    parent[arc.to] = Some((u, arc_idx));
                    queue.push_back(arc.to);
                }
            }
        }

        if !visited[dst] {
            let min_cut_s: BTreeSet<NodeId> = visited
                .iter()
                .enumerate()
                .filter_map(|(idx, &seen)| seen.then_some(nodes[idx]))
                .collect();

            let mut edge_flows = vec![
                EdgeFlow {
                    id: EdgeId(0),
                    from: NodeId(0),
                    to: NodeId(0),
                    capacity: 0,
                    flow: 0,
                };
                edges.len()
            ];
            for arcs in &adj {
                for arc in arcs {
                    if let Some(orig_idx) = arc.original_edge {
                        let e = edges[orig_idx];
                        let flow = e
                            .capacity
                            .checked_sub(arc.cap)
                            .ok_or(FlowError::CapacityOverflow)?;
                        edge_flows[orig_idx] = EdgeFlow {
                            id: e.id,
                            from: e.from,
                            to: e.to,
                            capacity: e.capacity,
                            flow,
                        };
                    }
                }
            }

            let mut min_cut_capacity: u64 = 0;
            for e in edges {
                if min_cut_s.contains(&e.from) && !min_cut_s.contains(&e.to) {
                    min_cut_capacity = min_cut_capacity
                        .checked_add(e.capacity)
                        .ok_or(FlowError::CapacityOverflow)?;
                }
            }

            return Ok(FlowResult {
                max_flow,
                edge_flows,
                min_cut_s,
                min_cut_capacity,
                augmentations,
                bfs_work,
            });
        }

        augmentations =
            augmentations
                .checked_add(1)
                .ok_or(FlowError::AugmentationLimitExceeded {
                    max_augmentations: limits.max_augmentations,
                })?;
        if augmentations > limits.max_augmentations {
            return Err(FlowError::AugmentationLimitExceeded {
                max_augmentations: limits.max_augmentations,
            });
        }

        let mut bottleneck = u64::MAX;
        let mut curr = dst;
        while let Some((u, arc_idx)) = parent[curr] {
            bottleneck = bottleneck.min(adj[u][arc_idx].cap);
            curr = u;
        }

        curr = dst;
        while let Some((u, arc_idx)) = parent[curr] {
            let rev_idx = adj[u][arc_idx].rev;
            let to = adj[u][arc_idx].to;
            adj[u][arc_idx].cap = adj[u][arc_idx]
                .cap
                .checked_sub(bottleneck)
                .ok_or(FlowError::CapacityOverflow)?;
            adj[to][rev_idx].cap = adj[to][rev_idx]
                .cap
                .checked_add(bottleneck)
                .ok_or(FlowError::CapacityOverflow)?;
            curr = u;
        }

        max_flow = max_flow
            .checked_add(bottleneck)
            .ok_or(FlowError::CapacityOverflow)?;
    }
}
