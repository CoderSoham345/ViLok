//! Isolated, bounded critical-path and schedule-slack analysis prototype (#463).
//!
//! # Model
//! Given a bounded DAG of local project tasks ([`TaskSpec { id, duration }`] with exact
//! nonnegative [`vilok::decimal::Decimal`] durations) and directed dependency edges
//! `(predecessor_id, successor_id)`, computes:
//! - a deterministic topological order,
//! - per-task `earliest_start`, `earliest_finish`, `latest_start`, `latest_finish`, `slack`,
//!   and `is_critical` flag,
//! - overall `makespan`, `horizon`, `critical_tasks`, and a deterministic `critical_path`.
//!
//! # Relation to #389
//! Issue #389 (deterministic topological ordering for local directed graphs) is still open
//! upstream with no merged module in `src/`. To avoid duplicating generic sorting logic
//! across prototypes while staying self-contained, this module implements Kahn's non-recursive
//! topological ordering with `BinaryHeap<Reverse<usize>>` declaration-order tie-breaking,
//! matching #389's contract so it can delegate directly once #389 lands.
//!
//! # Deterministic Behavior & Tie-Breaking
//! - Topological ordering breaks ties by ascending task declaration index (`0..n`).
//! - Disconnected/isolated tasks are scheduled starting at `0` and bounded by `horizon`.
//! - When an explicit `project_finish` is provided, `horizon = project_finish` (if
//!   `project_finish < makespan`, fails with [`ScheduleError::InfeasibleDeadline`]); otherwise
//!   `horizon = makespan`.
//! - When multiple critical paths exist, `critical_path` selects the lexicographically first
//!   critical chain by task declaration index.
//!
//! # Algorithmic Complexity & Resource Limits
//! - `O((V + E) log V)` for topological ordering and `O(V + E)` for forward/backward passes.
//! - All node/edge validations, queue operations, forward/backward relaxations, and output
//!   constructions charge `limits.max_work`; `max_tasks`, `max_edges`, and `max_output` are
//!   enforced upfront.
//!
//! # Failure Semantics & Limitations
//! - Fails atomically with [`ScheduleError`] on duplicate tasks, negative durations, unknown
//!   task references, duplicate edges, self-loops/cycles, infeasible explicit finish,
//!   arithmetic overflow, or resource limit exhaustion.

#![forbid(unsafe_code)]

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use vilok::decimal::Decimal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskSpec {
    pub id: u32,
    pub duration: Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduleLimits {
    pub max_tasks: usize,
    pub max_edges: usize,
    pub max_work: usize,
    pub max_output: usize,
}

impl Default for ScheduleLimits {
    fn default() -> Self {
        Self {
            max_tasks: 512,
            max_edges: 2_048,
            max_work: 200_000,
            max_output: 512,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskSchedule {
    pub id: u32,
    pub duration: Decimal,
    pub earliest_start: Decimal,
    pub earliest_finish: Decimal,
    pub latest_start: Decimal,
    pub latest_finish: Decimal,
    pub slack: Decimal,
    pub is_critical: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CriticalPathReport {
    pub topo_order: Vec<u32>,
    pub schedules: Vec<TaskSchedule>,
    pub makespan: Decimal,
    pub horizon: Decimal,
    pub critical_tasks: Vec<u32>,
    pub critical_path: Vec<u32>,
    pub work_used: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduleError {
    DuplicateTask(u32),
    NegativeDuration(u32),
    UnknownTask(u32),
    DuplicateEdge(u32, u32),
    CycleDetected,
    InfeasibleDeadline { makespan: Decimal, finish: Decimal },
    ArithmeticOverflow,
    LimitExceeded(String),
}

fn charge_work(work: &mut usize, max_work: usize, units: usize) -> Result<(), ScheduleError> {
    *work = work
        .checked_add(units)
        .filter(|total| *total <= max_work)
        .ok_or_else(|| ScheduleError::LimitExceeded(format!("work limit {max_work} exceeded")))?;
    Ok(())
}

/// Computes earliest/latest starts, slack, and deterministic critical path for a bounded DAG.
pub fn analyze_critical_path(
    tasks: &[TaskSpec],
    dependencies: &[(u32, u32)],
    project_finish: Option<Decimal>,
    limits: ScheduleLimits,
) -> Result<CriticalPathReport, ScheduleError> {
    if tasks.len() > limits.max_tasks {
        return Err(ScheduleError::LimitExceeded(format!(
            "task count {} exceeds limit {}",
            tasks.len(),
            limits.max_tasks
        )));
    }
    if tasks.len() > limits.max_output {
        return Err(ScheduleError::LimitExceeded(format!(
            "output count {} exceeds limit {}",
            tasks.len(),
            limits.max_output
        )));
    }
    if dependencies.len() > limits.max_edges {
        return Err(ScheduleError::LimitExceeded(format!(
            "edge count {} exceeds limit {}",
            dependencies.len(),
            limits.max_edges
        )));
    }

    let mut work = 0usize;
    let max_work = limits.max_work;

    let mut id_to_idx: BTreeMap<u32, usize> = BTreeMap::new();
    for (idx, task) in tasks.iter().enumerate() {
        charge_work(&mut work, max_work, 1)?;
        if task.duration.is_negative() {
            return Err(ScheduleError::NegativeDuration(task.id));
        }
        if id_to_idx.insert(task.id, idx).is_some() {
            return Err(ScheduleError::DuplicateTask(task.id));
        }
    }

    if let Some(finish) = project_finish
        && finish.is_negative()
    {
        return Err(ScheduleError::InfeasibleDeadline {
            makespan: Decimal::ZERO,
            finish,
        });
    }

    let n = tasks.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indegree: Vec<usize> = vec![0; n];
    let mut seen_edges: BTreeSet<(usize, usize)> = BTreeSet::new();

    for &(from_id, to_id) in dependencies {
        charge_work(&mut work, max_work, 1)?;
        let &u = id_to_idx
            .get(&from_id)
            .ok_or(ScheduleError::UnknownTask(from_id))?;
        let &v = id_to_idx
            .get(&to_id)
            .ok_or(ScheduleError::UnknownTask(to_id))?;
        if u == v {
            return Err(ScheduleError::CycleDetected);
        }
        if !seen_edges.insert((u, v)) {
            return Err(ScheduleError::DuplicateEdge(from_id, to_id));
        }
        adj[u].push(v);
        preds[v].push(u);
        indegree[v] += 1;
    }

    // Kahn's topological sort with declaration-order tie-breaking.
    let mut heap: BinaryHeap<Reverse<usize>> = BinaryHeap::new();
    for (idx, &deg) in indegree.iter().enumerate() {
        charge_work(&mut work, max_work, 1)?;
        if deg == 0 {
            heap.push(Reverse(idx));
        }
    }

    let mut topo_indices = Vec::with_capacity(n);
    while let Some(Reverse(u)) = heap.pop() {
        charge_work(&mut work, max_work, 1)?;
        topo_indices.push(u);
        for &v in &adj[u] {
            charge_work(&mut work, max_work, 1)?;
            indegree[v] -= 1;
            if indegree[v] == 0 {
                heap.push(Reverse(v));
            }
        }
    }

    if topo_indices.len() != n {
        return Err(ScheduleError::CycleDetected);
    }

    if n == 0 {
        return Ok(CriticalPathReport {
            topo_order: Vec::new(),
            schedules: Vec::new(),
            makespan: Decimal::ZERO,
            horizon: project_finish.unwrap_or(Decimal::ZERO),
            critical_tasks: Vec::new(),
            critical_path: Vec::new(),
            work_used: work,
        });
    }

    // Forward pass.
    let mut earliest_start = vec![Decimal::ZERO; n];
    let mut earliest_finish = vec![Decimal::ZERO; n];
    let mut makespan = Decimal::ZERO;

    for &u in &topo_indices {
        charge_work(&mut work, max_work, 1)?;
        let mut es = Decimal::ZERO;
        for &p in &preds[u] {
            charge_work(&mut work, max_work, 1)?;
            if earliest_finish[p] > es {
                es = earliest_finish[p];
            }
        }
        let ef = es
            .checked_add(tasks[u].duration)
            .map_err(|_| ScheduleError::ArithmeticOverflow)?;
        earliest_start[u] = es;
        earliest_finish[u] = ef;
        if ef > makespan {
            makespan = ef;
        }
    }

    let horizon = match project_finish {
        Some(finish) => {
            if finish < makespan {
                return Err(ScheduleError::InfeasibleDeadline { makespan, finish });
            }
            finish
        }
        None => makespan,
    };

    // Backward pass.
    let mut latest_start = vec![Decimal::ZERO; n];
    let mut latest_finish = vec![horizon; n];

    for &u in topo_indices.iter().rev() {
        charge_work(&mut work, max_work, 1)?;
        let mut lf = horizon;
        for &v in &adj[u] {
            charge_work(&mut work, max_work, 1)?;
            if latest_start[v] < lf {
                lf = latest_start[v];
            }
        }
        let ls = lf
            .checked_sub(tasks[u].duration)
            .map_err(|_| ScheduleError::ArithmeticOverflow)?;
        latest_finish[u] = lf;
        latest_start[u] = ls;
    }

    let mut schedules = Vec::with_capacity(n);
    let mut is_critical = vec![false; n];
    for u in 0..n {
        charge_work(&mut work, max_work, 1)?;
        let slack = latest_start[u]
            .checked_sub(earliest_start[u])
            .map_err(|_| ScheduleError::ArithmeticOverflow)?;
        let crit = slack.is_zero();
        is_critical[u] = crit;
        schedules.push(TaskSchedule {
            id: tasks[u].id,
            duration: tasks[u].duration,
            earliest_start: earliest_start[u],
            earliest_finish: earliest_finish[u],
            latest_start: latest_start[u],
            latest_finish: latest_finish[u],
            slack,
            is_critical: crit,
        });
    }

    let topo_order: Vec<u32> = topo_indices.iter().map(|&u| tasks[u].id).collect();
    let critical_tasks: Vec<u32> = topo_indices
        .iter()
        .copied()
        .filter(|&u| is_critical[u])
        .map(|u| tasks[u].id)
        .collect();

    // Deterministic critical path: start at earliest-declared critical root (earliest_start == 0),
    // follow tight critical edges (earliest_finish[u] == earliest_start[v]) by lowest declaration index.
    let mut critical_path = Vec::new();
    if let Some(mut cur) = (0..n).find(|&u| is_critical[u] && earliest_start[u].is_zero()) {
        critical_path.push(tasks[cur].id);
        loop {
            charge_work(&mut work, max_work, 1)?;
            let mut next_candidates: Vec<usize> = adj[cur]
                .iter()
                .copied()
                .filter(|&v| is_critical[v] && earliest_finish[cur] == earliest_start[v])
                .collect();
            next_candidates.sort_unstable();
            if let Some(&next) = next_candidates.first() {
                critical_path.push(tasks[next].id);
                cur = next;
            } else {
                break;
            }
        }
    }

    Ok(CriticalPathReport {
        topo_order,
        schedules,
        makespan,
        horizon,
        critical_tasks,
        critical_path,
        work_used: work,
    })
}
