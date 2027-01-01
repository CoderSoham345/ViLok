//! Proposal only: bounded Kruskal minimum spanning forest over undirected weighted graphs.
//!
//! `Limits`, `Error`, and input validation intentionally mirror `src/weighted_graph_prototype.rs`
//! (undirected mode) rather than importing it directly because:
//! 1. `weighted_graph_prototype` is a private `#[cfg(feature = "candidate-graph-library")]` module in
//!    `src/lib.rs`, whereas this module remains standalone and proposal-only.
//! 2. `weighted_graph_prototype::Graph` keeps `ids` and `adj` private and exposes no weighted
//!    edge-list accessor (`neighbors` returns unweighted vertex IDs and does not preserve input
//!    edge order), so Kruskal's deterministic input-order tie-breaking cannot extract `(u, v, w)`
//!    edges from `Graph` without modifying `src/weighted_graph_prototype.rs`.
#![forbid(unsafe_code)]

use crate::decimal::Decimal;

/// Resource bounds for [`minimum_spanning_forest`], matching `weighted_graph_prototype::Limits`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Maximum number of input vertices.
    pub nodes: usize,
    /// Maximum number of directed arcs (`2` per non-self-loop undirected edge, `1` per self-loop).
    pub arcs: usize,
    /// Maximum abstract work units before returning [`Error::Limit`].
    pub work: usize,
    /// Per-collection element cap: bounds each returned collection individually
    /// (`Forest::edges`, `Forest::components`, each `ComponentTree::vertices` and
    /// `ComponentTree::edges`, and `Forest::isolated_vertices`), not the sum across `Forest`.
    pub output: usize,
}

/// Validation and resource-limit errors, matching `weighted_graph_prototype::Error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    DuplicateNode,
    UnknownNode,
    DuplicateEdge,
    NegativeWeight,
    Overflow,
    Limit,
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForestEdge {
    pub from: u32,
    pub to: u32,
    pub weight: Decimal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentTree {
    pub vertices: Vec<u32>,
    pub edges: Vec<ForestEdge>,
    pub total_weight: Decimal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forest {
    pub edges: Vec<ForestEdge>,
    pub total_weight: Decimal,
    pub components: Vec<ComponentTree>,
    pub isolated_vertices: Vec<u32>,
}

impl Forest {
    pub fn component_count(&self) -> usize {
        self.components.len()
    }

    pub fn is_spanning_tree(&self) -> bool {
        self.components.len() <= 1
    }
}

#[derive(Clone, Copy)]
struct IndexedEdge {
    u: usize,
    v: usize,
    from: u32,
    to: u32,
    weight: Decimal,
    order: usize,
}

fn charge(left: &mut usize, units: usize) -> Result<()> {
    *left = left.checked_sub(units).ok_or(Error::Limit)?;
    Ok(())
}

fn tick(left: &mut usize) -> Result<()> {
    charge(left, 1)
}

fn push<T>(v: &mut Vec<T>, x: T) -> Result<()> {
    v.try_reserve(1).map_err(|_| Error::Limit)?;
    v.push(x);
    Ok(())
}

fn filled<T: Clone>(n: usize, x: T) -> Result<Vec<T>> {
    let mut v = Vec::new();
    v.try_reserve_exact(n).map_err(|_| Error::Limit)?;
    v.resize(n, x);
    Ok(v)
}

fn find_node(nodes: &[u32], id: u32, left: &mut usize) -> Result<usize> {
    for (idx, &node) in nodes.iter().enumerate() {
        tick(left)?;
        if node == id {
            return Ok(idx);
        }
    }
    Err(Error::UnknownNode)
}

fn dsu_find(parent: &mut [usize], mut x: usize, left: &mut usize) -> Result<usize> {
    let mut root = x;
    while parent[root] != root {
        tick(left)?;
        root = parent[root];
    }
    while parent[x] != root {
        tick(left)?;
        let next = parent[x];
        parent[x] = root;
        x = next;
    }
    Ok(root)
}

fn dsu_union(
    parent: &mut [usize],
    rank: &mut [usize],
    a: usize,
    b: usize,
    left: &mut usize,
) -> Result<bool> {
    let ra = dsu_find(parent, a, left)?;
    let rb = dsu_find(parent, b, left)?;
    if ra == rb {
        return Ok(false);
    }
    tick(left)?;
    if rank[ra] < rank[rb] {
        parent[ra] = rb;
    } else if rank[ra] > rank[rb] {
        parent[rb] = ra;
    } else {
        parent[rb] = ra;
        rank[ra] += 1;
    }
    Ok(true)
}

fn merge_sort_edges(edges: &mut Vec<IndexedEdge>, left: &mut usize) -> Result<()> {
    let n = edges.len();
    if n <= 1 {
        return Ok(());
    }
    charge(left, n)?;
    let mut scratch = Vec::new();
    scratch.try_reserve_exact(n).map_err(|_| Error::Limit)?;
    scratch.resize(n, edges[0]);

    let mut width = 1usize;
    while width < n {
        tick(left)?;
        let step = width.checked_mul(2).ok_or(Error::Limit)?;
        for (run, dst) in edges.chunks(step).zip(scratch.chunks_mut(step)) {
            let mid = run.len().min(width);
            let (l_slice, r_slice) = run.split_at(mid);
            let (mut l, mut r) = (0usize, 0usize);
            for slot in dst {
                tick(left)?;
                if r == r_slice.len()
                    || (l < l_slice.len()
                        && (l_slice[l].weight, l_slice[l].order)
                            <= (r_slice[r].weight, r_slice[r].order))
                {
                    *slot = l_slice[l];
                    l += 1;
                } else {
                    *slot = r_slice[r];
                    r += 1;
                }
            }
        }
        std::mem::swap(edges, &mut scratch);
        width = step;
    }
    Ok(())
}

/// Computes a bounded Kruskal minimum spanning forest over an undirected weighted graph.
///
/// Ties between equal-weight edges are broken deterministically by input edge order.
/// Isolated vertices are preserved as single-vertex components with zero weight.
/// `limits.output` bounds each returned collection individually (`Forest::edges`,
/// `Forest::components`, each `ComponentTree::vertices` and `ComponentTree::edges`, and
/// `Forest::isolated_vertices`), rather than the combined element count across `Forest`.
pub fn minimum_spanning_forest(
    ids: &[u32],
    edges: &[(u32, u32, Decimal)],
    limits: Limits,
) -> Result<Forest> {
    let mut left = limits.work;
    tick(&mut left)?;

    if ids.len() > limits.nodes || edges.len() > limits.arcs {
        return Err(Error::Limit);
    }

    charge(&mut left, ids.len())?;
    let mut nodes = Vec::new();
    nodes
        .try_reserve_exact(ids.len())
        .map_err(|_| Error::Limit)?;
    for &id in ids {
        tick(&mut left)?;
        match find_node(&nodes, id, &mut left) {
            Ok(_) => return Err(Error::DuplicateNode),
            Err(Error::UnknownNode) => {}
            Err(e) => return Err(e),
        }
        push(&mut nodes, id)?;
    }

    let n = nodes.len();
    charge(&mut left, n.checked_add(edges.len()).ok_or(Error::Limit)?)?;
    let mut seen_adj = filled(n, Vec::<usize>::new())?;
    let mut indexed_edges = Vec::new();
    indexed_edges
        .try_reserve_exact(edges.len())
        .map_err(|_| Error::Limit)?;
    let mut arcs = 0usize;

    for (order, &(from, to, weight)) in edges.iter().enumerate() {
        tick(&mut left)?;
        if weight.is_negative() {
            return Err(Error::NegativeWeight);
        }
        let u = find_node(&nodes, from, &mut left)?;
        let v = find_node(&nodes, to, &mut left)?;
        let reverse = u != v;
        arcs = arcs
            .checked_add(if reverse { 2 } else { 1 })
            .ok_or(Error::Limit)?;
        if arcs > limits.arcs {
            return Err(Error::Limit);
        }
        for &existing in &seen_adj[u] {
            tick(&mut left)?;
            if existing == v {
                return Err(Error::DuplicateEdge);
            }
        }
        push(&mut seen_adj[u], v)?;
        if reverse {
            push(&mut seen_adj[v], u)?;
        }
        push(
            &mut indexed_edges,
            IndexedEdge {
                u,
                v,
                from,
                to,
                weight,
                order,
            },
        )?;
    }
    drop(seen_adj);

    merge_sort_edges(&mut indexed_edges, &mut left)?;

    charge(&mut left, n.checked_mul(2).ok_or(Error::Limit)?)?;
    let mut parent = Vec::new();
    parent.try_reserve_exact(n).map_err(|_| Error::Limit)?;
    for i in 0..n {
        parent.push(i);
    }
    let mut rank = filled(n, 0usize)?;

    let mut forest_edges = Vec::new();
    let mut total_weight = Decimal::ZERO;
    let mut selected_indices = Vec::new();

    for edge in &indexed_edges {
        tick(&mut left)?;
        if edge.u == edge.v {
            // Self-loops cannot be part of a spanning forest.
            continue;
        }
        if dsu_union(&mut parent, &mut rank, edge.u, edge.v, &mut left)? {
            if forest_edges.len() >= limits.output {
                return Err(Error::Limit);
            }
            total_weight = total_weight
                .checked_add(edge.weight)
                .map_err(|_| Error::Overflow)?;
            push(
                &mut forest_edges,
                ForestEdge {
                    from: edge.from,
                    to: edge.to,
                    weight: edge.weight,
                },
            )?;
            push(&mut selected_indices, edge.u)?;
        }
    }

    // Group vertices and selected edges into deterministic components ordered by `ids`.
    charge(&mut left, n)?;
    let mut root_to_comp = filled(n, None::<usize>)?;
    let mut components = Vec::<ComponentTree>::new();

    for (v_idx, &id) in nodes.iter().enumerate() {
        tick(&mut left)?;
        let root = dsu_find(&mut parent, v_idx, &mut left)?;
        let comp_idx = match root_to_comp[root] {
            Some(idx) => idx,
            None => {
                if components.len() >= limits.output {
                    return Err(Error::Limit);
                }
                let idx = components.len();
                root_to_comp[root] = Some(idx);
                push(
                    &mut components,
                    ComponentTree {
                        vertices: Vec::new(),
                        edges: Vec::new(),
                        total_weight: Decimal::ZERO,
                    },
                )?;
                idx
            }
        };
        if components[comp_idx].vertices.len() >= limits.output {
            return Err(Error::Limit);
        }
        push(&mut components[comp_idx].vertices, id)?;
    }

    for (edge, &u_idx) in forest_edges.iter().zip(selected_indices.iter()) {
        tick(&mut left)?;
        let root = dsu_find(&mut parent, u_idx, &mut left)?;
        let comp_idx = root_to_comp[root].ok_or(Error::Limit)?;
        components[comp_idx].total_weight = components[comp_idx]
            .total_weight
            .checked_add(edge.weight)
            .map_err(|_| Error::Overflow)?;
        push(&mut components[comp_idx].edges, *edge)?;
    }

    let mut isolated_vertices = Vec::new();
    for comp in &components {
        tick(&mut left)?;
        if comp.edges.is_empty() && comp.vertices.len() == 1 {
            if isolated_vertices.len() >= limits.output {
                return Err(Error::Limit);
            }
            push(&mut isolated_vertices, comp.vertices[0])?;
        }
    }

    Ok(Forest {
        edges: forest_edges,
        total_weight,
        components,
        isolated_vertices,
    })
}
