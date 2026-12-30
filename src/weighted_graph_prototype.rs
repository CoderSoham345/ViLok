//! Proposal only: exact weighted routes between synthetic numeric identifiers.
#![forbid(unsafe_code)]
use vilok::decimal::Decimal;

#[derive(Clone, Copy)]
pub struct Limits {
    pub nodes: usize,
    pub arcs: usize,
    pub work: usize,
    pub output: usize,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    DuplicateNode,
    UnknownNode,
    DuplicateEdge,
    NegativeWeight,
    Overflow,
    Limit,
}
type Result<T> = std::result::Result<T, Error>;
fn tick(left: &mut usize) -> Result<()> {
    *left = left.checked_sub(1).ok_or(Error::Limit)?;
    Ok(())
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
pub struct Graph {
    ids: Vec<u32>,
    adj: Vec<Vec<(usize, Decimal)>>,
    limits: Limits,
}
impl Graph {
    fn index(&self, id: u32, left: &mut usize) -> Result<usize> {
        for (i, &x) in self.ids.iter().enumerate() {
            tick(left)?;
            if x == id {
                return Ok(i);
            }
        }
        Err(Error::UnknownNode)
    }
    fn arc(&mut self, a: usize, b: usize, w: Decimal, left: &mut usize) -> Result<()> {
        for &(to, _) in &self.adj[a] {
            tick(left)?;
            if to == b {
                return Err(Error::DuplicateEdge);
            }
        }
        push(&mut self.adj[a], (b, w))
    }
    pub fn new(
        ids: &[u32],
        edges: &[(u32, u32, Decimal)],
        directed: bool,
        limits: Limits,
    ) -> Result<Self> {
        if ids.len() > limits.nodes || edges.len() > limits.arcs {
            return Err(Error::Limit);
        }
        let mut g = Self {
            ids: Vec::new(),
            adj: Vec::new(),
            limits,
        };
        let mut left = limits.work;
        for &id in ids {
            tick(&mut left)?;
            match g.index(id, &mut left) {
                Ok(_) => return Err(Error::DuplicateNode),
                Err(Error::UnknownNode) => {}
                Err(e) => return Err(e),
            };
            push(&mut g.ids, id)?;
            push(&mut g.adj, Vec::new())?;
        }
        let mut arcs = 0usize;
        for &(a, b, w) in edges {
            tick(&mut left)?;
            if w.is_negative() {
                return Err(Error::NegativeWeight);
            }
            let i = g.index(a, &mut left)?;
            let j = g.index(b, &mut left)?;
            let reverse = !directed && i != j;
            arcs = arcs
                .checked_add(if reverse { 2 } else { 1 })
                .ok_or(Error::Limit)?;
            if arcs > limits.arcs {
                return Err(Error::Limit);
            }
            g.arc(i, j, w, &mut left)?;
            if reverse {
                g.arc(j, i, w, &mut left)?;
            }
        }
        Ok(g)
    }
    pub fn neighbors(&self, id: u32) -> Result<Vec<u32>> {
        let mut left = self.limits.work;
        let a = self.index(id, &mut left)?;
        let mut out = Vec::new();
        if self.adj[a].len() > self.limits.output {
            return Err(Error::Limit);
        }
        for &(j, _) in &self.adj[a] {
            tick(&mut left)?;
            push(&mut out, self.ids[j])?
        }
        Ok(out)
    }
    pub fn reachable(&self, src: u32, dst: u32) -> Result<bool> {
        let mut left = self.limits.work;
        let s = self.index(src, &mut left)?;
        let t = self.index(dst, &mut left)?;
        if s == t {
            return Ok(true);
        }
        let n = self.ids.len();
        left = left.checked_sub(n).ok_or(Error::Limit)?;
        let mut seen = filled(n, false)?;
        let mut stack = Vec::new();
        push(&mut stack, s)?;
        seen[s] = true;
        while let Some(i) = stack.pop() {
            tick(&mut left)?;
            for &(j, _) in &self.adj[i] {
                tick(&mut left)?;
                if j == t {
                    return Ok(true);
                }
                if !seen[j] {
                    seen[j] = true;
                    push(&mut stack, j)?
                }
            }
        }
        Ok(false)
    }
    pub fn shortest(&self, src: u32, dst: u32) -> Result<Option<(Decimal, Vec<u32>)>> {
        let mut left = self.limits.work;
        let s = self.index(src, &mut left)?;
        let t = self.index(dst, &mut left)?;
        let n = self.ids.len();
        left = left
            .checked_sub(n.checked_mul(3).ok_or(Error::Limit)?)
            .ok_or(Error::Limit)?;
        let mut dist = filled(n, None)?;
        let mut prev = filled(n, None)?;
        let mut used = filled(n, false)?;
        dist[s] = Some(Decimal::ZERO);
        loop {
            let mut best: Option<(Decimal, usize)> = None;
            for i in 0..n {
                tick(&mut left)?;
                if !used[i]
                    && let Some(d) = dist[i]
                    && best.is_none_or(|x| (d, i) < x)
                {
                    best = Some((d, i))
                }
            }
            let Some((d, i)) = best else { return Ok(None) };
            if i == t {
                let mut path = Vec::new();
                let mut k = i;
                loop {
                    tick(&mut left)?;
                    if path.len() >= self.limits.output {
                        return Err(Error::Limit);
                    }
                    push(&mut path, self.ids[k])?;
                    if k == s {
                        break;
                    }
                    k = prev[k].expect("a reached non-source node has a predecessor")
                }
                path.reverse();
                return Ok(Some((d, path)));
            }
            used[i] = true;
            for &(j, w) in &self.adj[i] {
                tick(&mut left)?;
                if used[j] {
                    continue;
                }
                let next = d.checked_add(w).map_err(|_| Error::Overflow)?;
                if dist[j].is_none_or(|old| next < old) {
                    dist[j] = Some(next);
                    prev[j] = Some(i)
                }
            }
        }
    }
}
