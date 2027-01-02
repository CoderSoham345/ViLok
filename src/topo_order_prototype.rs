//! Proposal only: deterministic iterative topological ordering for local directed graphs.
#![forbid(unsafe_code)]

use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Resource limits enforced while building and ordering a directed graph.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub nodes: usize,
    pub arcs: usize,
    pub work: usize,
    pub output: usize,
}

/// Validation, cycle, and bound errors produced by [`DirectedGraph`].
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    DuplicateNode,
    UnknownNode,
    DuplicateEdge,
    SelfLoop(u32),
    Cycle(Vec<u32>),
    Limit,
}

type Result<T> = std::result::Result<T, Error>;

fn tick(left: &mut usize) -> Result<()> {
    *left = left.checked_sub(1).ok_or(Error::Limit)?;
    Ok(())
}

fn push<T>(items: &mut Vec<T>, value: T) -> Result<()> {
    items.try_reserve(1).map_err(|_| Error::Limit)?;
    items.push(value);
    Ok(())
}

fn filled<T: Clone>(len: usize, value: T) -> Result<Vec<T>> {
    let mut items = Vec::new();
    items.try_reserve_exact(len).map_err(|_| Error::Limit)?;
    items.resize(len, value);
    Ok(items)
}

/// Directed graph stored as a declaration-ordered vertex list and adjacency table.
pub struct DirectedGraph {
    ids: Vec<u32>,
    adj: Vec<Vec<usize>>,
    in_degree: Vec<usize>,
    edges: usize,
    limits: Limits,
}

impl DirectedGraph {
    fn index(&self, id: u32, left: &mut usize) -> Result<usize> {
        for (i, &existing) in self.ids.iter().enumerate() {
            tick(left)?;
            if existing == id {
                return Ok(i);
            }
        }
        Err(Error::UnknownNode)
    }

    fn add_arc(&mut self, from: usize, to: usize, left: &mut usize) -> Result<()> {
        for &existing in &self.adj[from] {
            tick(left)?;
            if existing == to {
                return Err(Error::DuplicateEdge);
            }
        }
        push(&mut self.adj[from], to)?;
        self.in_degree[to] = self.in_degree[to].checked_add(1).ok_or(Error::Limit)?;
        Ok(())
    }

    /// Build a validated directed graph from declared vertex IDs and `(from, to)` arcs.
    ///
    /// Rejects duplicate vertices, unknown arc endpoints, self-loops, duplicate arcs,
    /// and inputs exceeding `limits`.
    pub fn new(ids: &[u32], edges: &[(u32, u32)], limits: Limits) -> Result<Self> {
        if ids.len() > limits.nodes || edges.len() > limits.arcs {
            return Err(Error::Limit);
        }

        let mut graph = Self {
            ids: Vec::new(),
            adj: Vec::new(),
            in_degree: Vec::new(),
            edges: 0,
            limits,
        };
        let mut left = limits.work;

        for &id in ids {
            tick(&mut left)?;
            match graph.index(id, &mut left) {
                Ok(_) => return Err(Error::DuplicateNode),
                Err(Error::UnknownNode) => {}
                Err(err) => return Err(err),
            }
            push(&mut graph.ids, id)?;
            push(&mut graph.adj, Vec::new())?;
            push(&mut graph.in_degree, 0)?;
        }

        for &(from_id, to_id) in edges {
            tick(&mut left)?;
            let from = graph.index(from_id, &mut left)?;
            let to = graph.index(to_id, &mut left)?;
            if from == to {
                return Err(Error::SelfLoop(from_id));
            }
            graph.add_arc(from, to, &mut left)?;
            graph.edges = graph.edges.checked_add(1).ok_or(Error::Limit)?;
        }

        Ok(graph)
    }

    pub fn vertex_count(&self) -> usize {
        self.ids.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges
    }

    /// Compute a deterministic topological order using iterative Kahn's algorithm.
    ///
    /// Ties among ready vertices are always broken by earliest declaration index in `ids`.
    /// Returns [`Error::Cycle`] listing the blocked vertices in declaration order when a
    /// cycle prevents ordering every vertex. Uses no recursion and enforces `limits.work`
    /// and `limits.output`.
    pub fn topological_order(&self) -> Result<Vec<u32>> {
        let count = self.ids.len();
        if count > self.limits.output {
            return Err(Error::Limit);
        }

        let mut left = self.limits.work;
        left = left.checked_sub(count).ok_or(Error::Limit)?;

        let mut remaining_in = self.in_degree.clone();
        let mut placed = filled(count, false)?;
        let mut ready: BinaryHeap<Reverse<usize>> = BinaryHeap::new();

        for (i, &deg) in remaining_in.iter().enumerate() {
            tick(&mut left)?;
            if deg == 0 {
                ready.push(Reverse(i));
            }
        }

        let mut order = Vec::new();
        order.try_reserve_exact(count).map_err(|_| Error::Limit)?;

        while let Some(Reverse(current)) = ready.pop() {
            tick(&mut left)?;
            if placed[current] {
                continue;
            }
            placed[current] = true;
            order.push(self.ids[current]);

            for &next in &self.adj[current] {
                tick(&mut left)?;
                remaining_in[next] = remaining_in[next].checked_sub(1).ok_or(Error::Limit)?;
                if remaining_in[next] == 0 {
                    ready.push(Reverse(next));
                }
            }
        }

        if order.len() < count {
            let mut blocked = Vec::new();
            for (i, &is_placed) in placed.iter().enumerate() {
                tick(&mut left)?;
                if !is_placed {
                    push(&mut blocked, self.ids[i])?;
                }
            }
            return Err(Error::Cycle(blocked));
        }

        Ok(order)
    }
}
