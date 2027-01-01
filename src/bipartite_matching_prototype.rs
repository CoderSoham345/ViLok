//! Isolated, deterministic, bounded bipartite maximum-cardinality matching
//! prototype (#435). Pure in-memory model over explicitly supplied left/right
//! vertex sets and local candidate edges; no network, I/O, or new ViLok syntax.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, VecDeque};
use std::fmt;

pub const MAX_VERTICES_PER_SIDE: usize = 1_024;
pub const MAX_EDGES: usize = 16_384;
pub const MAX_WORK: usize = 262_144;

/// Inclusive resource limits for bounded bipartite matching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchingLimits {
    pub max_vertices_per_side: usize,
    pub max_edges: usize,
    pub max_work: usize,
}

impl Default for MatchingLimits {
    fn default() -> Self {
        Self {
            max_vertices_per_side: MAX_VERTICES_PER_SIDE,
            max_edges: MAX_EDGES,
            max_work: MAX_WORK,
        }
    }
}

/// Deterministic maximum-cardinality matching result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchingResult {
    /// Matched `(left_vertex, right_vertex)` pairs in ascending `left_vertices` order.
    pub pairs: Vec<(String, String)>,
    pub unmatched_left: Vec<String>,
    pub unmatched_right: Vec<String>,
    pub work_used: usize,
}

/// Checked failure modes for bipartite matching.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatchingError {
    TooManyVertices {
        side: &'static str,
        len: usize,
        max: usize,
    },
    TooManyEdges {
        len: usize,
        max: usize,
    },
    DuplicateLeftVertex {
        name: String,
    },
    DuplicateRightVertex {
        name: String,
    },
    OverlappingPartitionVertex {
        name: String,
    },
    InvalidCrossPartitionEdge {
        index: usize,
        from: String,
        to: String,
    },
    WorkLimitExceeded {
        max: usize,
    },
}

impl fmt::Display for MatchingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyVertices { side, len, max } => {
                write!(
                    formatter,
                    "{side} partition has {len} vertices, exceeding limit {max}."
                )
            }
            Self::TooManyEdges { len, max } => {
                write!(
                    formatter,
                    "edge list has {len} edges, exceeding limit {max}."
                )
            }
            Self::DuplicateLeftVertex { name } => {
                write!(formatter, "duplicate left vertex '{name}'.")
            }
            Self::DuplicateRightVertex { name } => {
                write!(formatter, "duplicate right vertex '{name}'.")
            }
            Self::OverlappingPartitionVertex { name } => {
                write!(
                    formatter,
                    "vertex '{name}' appears in both left and right partitions."
                )
            }
            Self::InvalidCrossPartitionEdge { index, from, to } => {
                write!(
                    formatter,
                    "edge {index} ({from} -> {to}) is not a valid left-to-right candidate edge."
                )
            }
            Self::WorkLimitExceeded { max } => {
                write!(formatter, "matching traversal exceeded work limit {max}.")
            }
        }
    }
}

fn charge(work_used: &mut usize, amount: usize, max_work: usize) -> Result<(), MatchingError> {
    let next = work_used.saturating_add(amount);
    if next > max_work {
        return Err(MatchingError::WorkLimitExceeded { max: max_work });
    }
    *work_used = next;
    Ok(())
}

/// Compute a deterministic maximum-cardinality matching via Hopcroft-Karp.
///
/// Tie-breaking policy:
/// - Left vertices are scanned in the exact order supplied in `left_vertices`.
/// - For each left vertex, candidate right neighbors are deduplicated and
///   sorted in ascending order of their index in `right_vertices`.
/// - BFS and DFS explore vertices and neighbors in those canonical orders,
///   guaranteeing a unique deterministic matching when multiple optimal
///   matchings exist.
pub fn max_bipartite_matching(
    left_vertices: &[&str],
    right_vertices: &[&str],
    edges: &[(&str, &str)],
    limits: MatchingLimits,
) -> Result<MatchingResult, MatchingError> {
    let max_v = limits.max_vertices_per_side.min(MAX_VERTICES_PER_SIDE);
    if left_vertices.len() > max_v {
        return Err(MatchingError::TooManyVertices {
            side: "left",
            len: left_vertices.len(),
            max: max_v,
        });
    }
    if right_vertices.len() > max_v {
        return Err(MatchingError::TooManyVertices {
            side: "right",
            len: right_vertices.len(),
            max: max_v,
        });
    }
    let max_e = limits.max_edges.min(MAX_EDGES);
    if edges.len() > max_e {
        return Err(MatchingError::TooManyEdges {
            len: edges.len(),
            max: max_e,
        });
    }

    let max_work = limits.max_work.min(MAX_WORK);
    let mut work_used = 0usize;

    let mut left_index = BTreeMap::new();
    for (idx, &name) in left_vertices.iter().enumerate() {
        charge(&mut work_used, 1, max_work)?;
        if left_index.insert(name, idx).is_some() {
            return Err(MatchingError::DuplicateLeftVertex {
                name: name.to_string(),
            });
        }
    }

    let mut right_index = BTreeMap::new();
    for (idx, &name) in right_vertices.iter().enumerate() {
        charge(&mut work_used, 1, max_work)?;
        if left_index.contains_key(name) {
            return Err(MatchingError::OverlappingPartitionVertex {
                name: name.to_string(),
            });
        }
        if right_index.insert(name, idx).is_some() {
            return Err(MatchingError::DuplicateRightVertex {
                name: name.to_string(),
            });
        }
    }

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); left_vertices.len()];
    for (idx, &(u_name, v_name)) in edges.iter().enumerate() {
        charge(&mut work_used, 1, max_work)?;
        let Some(&u) = left_index.get(u_name) else {
            return Err(MatchingError::InvalidCrossPartitionEdge {
                index: idx,
                from: u_name.to_string(),
                to: v_name.to_string(),
            });
        };
        let Some(&v) = right_index.get(v_name) else {
            return Err(MatchingError::InvalidCrossPartitionEdge {
                index: idx,
                from: u_name.to_string(),
                to: v_name.to_string(),
            });
        };
        adj[u].push(v);
    }

    // Canonicalize neighbor lists: ascending right index, deduplicated.
    for neighbors in &mut adj {
        neighbors.sort_unstable();
        neighbors.dedup();
    }

    let n_left = left_vertices.len();
    let n_right = right_vertices.len();
    let mut pair_left: Vec<Option<usize>> = vec![None; n_left];
    let mut pair_right: Vec<Option<usize>> = vec![None; n_right];
    let mut dist: Vec<usize> = vec![usize::MAX; n_left];

    loop {
        // BFS to build shortest-augmenting-path layer graph.
        let mut queue = VecDeque::new();
        let mut found_augmenting = false;
        for u in 0..n_left {
            charge(&mut work_used, 1, max_work)?;
            if pair_left[u].is_none() {
                dist[u] = 0;
                queue.push_back(u);
            } else {
                dist[u] = usize::MAX;
            }
        }

        while let Some(u) = queue.pop_front() {
            charge(&mut work_used, 1, max_work)?;
            for &v in &adj[u] {
                charge(&mut work_used, 1, max_work)?;
                match pair_right[v] {
                    None => {
                        found_augmenting = true;
                    }
                    Some(next_u) => {
                        if dist[next_u] == usize::MAX {
                            dist[next_u] = dist[u] + 1;
                            queue.push_back(next_u);
                        }
                    }
                }
            }
        }

        if !found_augmenting {
            break;
        }

        // DFS along shortest-augmenting-path layers in deterministic order.
        for u in 0..n_left {
            if pair_left[u].is_none() {
                let _ = dfs_augment(
                    u,
                    &adj,
                    &mut pair_left,
                    &mut pair_right,
                    &mut dist,
                    &mut work_used,
                    max_work,
                )?;
            }
        }
    }

    let mut pairs = Vec::new();
    let mut unmatched_left = Vec::new();
    for (u, &matched) in pair_left.iter().enumerate() {
        match matched {
            Some(v) => pairs.push((left_vertices[u].to_string(), right_vertices[v].to_string())),
            None => unmatched_left.push(left_vertices[u].to_string()),
        }
    }

    let mut unmatched_right = Vec::new();
    for (v, &matched) in pair_right.iter().enumerate() {
        if matched.is_none() {
            unmatched_right.push(right_vertices[v].to_string());
        }
    }

    Ok(MatchingResult {
        pairs,
        unmatched_left,
        unmatched_right,
        work_used,
    })
}

fn dfs_augment(
    u: usize,
    adj: &[Vec<usize>],
    pair_left: &mut [Option<usize>],
    pair_right: &mut [Option<usize>],
    dist: &mut [usize],
    work_used: &mut usize,
    max_work: usize,
) -> Result<bool, MatchingError> {
    charge(work_used, 1, max_work)?;
    for &v in &adj[u] {
        charge(work_used, 1, max_work)?;
        match pair_right[v] {
            None => {
                pair_right[v] = Some(u);
                pair_left[u] = Some(v);
                return Ok(true);
            }
            Some(next_u) => {
                if dist[next_u] == dist[u] + 1
                    && dfs_augment(
                        next_u, adj, pair_left, pair_right, dist, work_used, max_work,
                    )?
                {
                    pair_right[v] = Some(u);
                    pair_left[u] = Some(v);
                    return Ok(true);
                }
            }
        }
    }
    dist[u] = usize::MAX;
    Ok(false)
}
