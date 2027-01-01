//! Proposal only: deterministic keyed headless GUI scene reconciliation.
//!
//! This prototype is isolated from the ViLok runtime, `#411` undo/redo history,
//! and `#441` accessibility snapshots. It does not touch `src/lib.rs`,
//! `Cargo.toml`, or any host I/O or permission surfaces.
//!
//! # Model
//!
//! A [`Scene`] is an immutable, bounded tree of [`SceneNode`] values keyed by
//! stable [`ControlKey`] identifiers. Each node specifies an optional parent
//! key, a [`ControlKind`], and [`ControlProps`]. Sibling order is defined by
//! the order in which nodes with the same parent appear in `Scene::nodes`.
//!
//! Ephemeral user state (text drafts, numeric drafts, toggle state) and
//! keyboard focus live in [`RuntimeState`], keyed by [`ControlKey`]. When
//! reconciling `prev` -> `next`:
//! - Controls whose key and compatible [`ControlKind`] survive retain their
//!   [`ControlState`].
//! - Incompatible kind changes reset the control's state.
//! - Focus is preserved when the focused key survives and remains focusable,
//!   unless `next.focus` explicitly requests a different valid focusable key.
//!
//! # Deterministic Behavior
//!
//! - All maps and sets use `BTreeMap` / `BTreeSet` (no randomized hashing).
//! - Validation traverses nodes in input order and checks depth/cycles
//!   deterministically.
//! - [`ChangePlan`] operations are emitted in a fixed order:
//!   1. `ReplaceKind` and `UpdateProps` (top-down pre-order of `next`)
//!   2. `Insert` and `Move` (top-down pre-order of `next`, using Longest
//!      Increasing Subsequence over surviving same-parent children to emit the
//!      minimal number of `Move` operations)
//!   3. `Remove` (bottom-up post-order of `prev` so children precede parents,
//!      after any reparented surviving children have been moved out)
//!   4. `SetFocus` (at most one, only when focus actually changes)
//! - Before returning, the full [`ChangePlan`] is simulated against `prev` and
//!   verified to produce `next` exactly.
//!
//! # Algorithmic Complexity
//!
//! Let $N = |\text{prev}| + |\text{next}|$, $D$ be the maximum tree depth, and
//! $C$ be the maximum number of children under a single parent:
//! - Validation: $O(N \log N)$ time, $O(N)$ space.
//! - Diff & LIS move minimization: $O(N \log N + \sum C \log C)$ time, $O(N)$ space.
//! - Plan simulation/verification: $O(N \log N + |\text{ops}| \cdot D)$ time, $O(N)$ space.
//!
//! # Explicit Resource Limits
//!
//! [`ReconcileBudget`] bounds:
//! - `max_nodes`: maximum nodes allowed in each scene (default: 64)
//! - `max_depth`: maximum 1-based tree depth (root = 1; default: 16)
//! - `max_operations`: maximum [`ChangeOp`] entries in a plan (default: 128)
//! - `max_work`: maximum abstract work units charged *before* each step (default: 4096)
//!
//! # Failure Semantics
//!
//! Any invalid input (empty scene, duplicate key, missing parent, multiple
//! roots, cycle, invalid/non-focusable focus target) or budget exceedance
//! fails immediately with a typed [`ReconcileError`] without returning a
//! partial plan.
//!
//! # Remaining Limitations
//!
//! - Single-root tree model; multi-window scenes are out of scope.
//! - Sibling move minimization uses $O(C \log C)$ LIS per parent; cross-parent
//!   subtree moves emit one `Move` for the reparented node and preserve its
//!   subtree structure, while children within the new parent are ordered by
//!   LIS.
//! - No layout geometry, rendering, or platform event dispatch.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

/// Default inclusive maximum number of nodes per scene.
pub const DEFAULT_MAX_NODES: usize = 64;
/// Default inclusive maximum 1-based tree depth (root has depth 1).
pub const DEFAULT_MAX_DEPTH: usize = 16;
/// Default inclusive maximum number of operations in a [`ChangePlan`].
pub const DEFAULT_MAX_OPERATIONS: usize = 128;
/// Default inclusive maximum work units for one reconciliation pass.
pub const DEFAULT_MAX_WORK: usize = 4096;

/// Stable control identifier across scene updates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ControlKey(pub u64);

/// Headless GUI control kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ControlKind {
    Panel,
    Row,
    Column,
    Label,
    TextBox,
    NumberBox,
    TextOutput,
    NumberOutput,
    Button,
    Toggle,
}

impl ControlKind {
    /// Returns `true` if controls of this kind can hold keyboard focus.
    pub fn is_focusable(self) -> bool {
        matches!(
            self,
            Self::TextBox | Self::NumberBox | Self::Button | Self::Toggle
        )
    }
}

/// Immutable control configuration properties.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlProps {
    pub label: String,
    pub enabled: bool,
    pub visible: bool,
}

impl ControlProps {
    pub fn new(label: impl Into<String>, enabled: bool, visible: bool) -> Self {
        Self {
            label: label.into(),
            enabled,
            visible,
        }
    }
}

/// Ephemeral user state associated with a control key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlState {
    None,
    TextDraft(String),
    NumberDraft { raw: String, valid: bool },
    ToggleChecked(bool),
}

impl ControlState {
    /// Returns `true` if this state is compatible with `kind`.
    pub fn is_compatible_with(&self, kind: ControlKind) -> bool {
        match self {
            Self::None => true,
            Self::TextDraft(_) => kind == ControlKind::TextBox,
            Self::NumberDraft { .. } => kind == ControlKind::NumberBox,
            Self::ToggleChecked(_) => kind == ControlKind::Toggle,
        }
    }
}

/// Mutable runtime state preserved across compatible reconciliations.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct RuntimeState {
    pub states: BTreeMap<ControlKey, ControlState>,
    pub focus: Option<ControlKey>,
}

/// Single node in an immutable [`Scene`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneNode {
    pub key: ControlKey,
    pub parent: Option<ControlKey>,
    pub kind: ControlKind,
    pub props: ControlProps,
}

impl SceneNode {
    pub fn new(
        key: ControlKey,
        parent: Option<ControlKey>,
        kind: ControlKind,
        props: ControlProps,
    ) -> Self {
        Self {
            key,
            parent,
            kind,
            props,
        }
    }
}

/// Immutable headless scene description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    pub nodes: Vec<SceneNode>,
    pub focus: Option<ControlKey>,
}

impl Scene {
    pub fn new(nodes: Vec<SceneNode>, focus: Option<ControlKey>) -> Self {
        Self { nodes, focus }
    }
}

/// Explicit resource limits for scene validation and reconciliation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReconcileBudget {
    pub max_nodes: usize,
    pub max_depth: usize,
    pub max_operations: usize,
    pub max_work: usize,
}

impl Default for ReconcileBudget {
    fn default() -> Self {
        Self {
            max_nodes: DEFAULT_MAX_NODES,
            max_depth: DEFAULT_MAX_DEPTH,
            max_operations: DEFAULT_MAX_OPERATIONS,
            max_work: DEFAULT_MAX_WORK,
        }
    }
}

/// Deterministic operation in a [`ChangePlan`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChangeOp {
    Remove {
        key: ControlKey,
    },
    Insert {
        key: ControlKey,
        parent: Option<ControlKey>,
        index: usize,
        kind: ControlKind,
        props: ControlProps,
    },
    ReplaceKind {
        key: ControlKey,
        from: ControlKind,
        to: ControlKind,
        preserved_state: bool,
    },
    UpdateProps {
        key: ControlKey,
        props: ControlProps,
    },
    Move {
        key: ControlKey,
        from_parent: Option<ControlKey>,
        from_index: usize,
        to_parent: Option<ControlKey>,
        to_index: usize,
    },
    SetFocus {
        from: Option<ControlKey>,
        to: Option<ControlKey>,
    },
}

/// Validated, deterministic change plan and resulting runtime state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangePlan {
    pub ops: Vec<ChangeOp>,
    pub next_state: RuntimeState,
    pub work_used: usize,
}

/// Errors returned by scene validation or reconciliation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReconcileError {
    EmptyScene,
    NodeLimitExceeded {
        count: usize,
        max_nodes: usize,
    },
    DuplicateKey(ControlKey),
    MissingParent {
        key: ControlKey,
        parent: ControlKey,
    },
    MultipleRoots {
        first: ControlKey,
        extra: ControlKey,
    },
    CycleDetected(ControlKey),
    DepthLimitExceeded {
        key: ControlKey,
        depth: usize,
        max_depth: usize,
    },
    InvalidFocusTarget(ControlKey),
    NonFocusableTarget(ControlKey),
    OperationBudgetExceeded {
        count: usize,
        max_operations: usize,
    },
    WorkBudgetExceeded {
        used: usize,
        needed: usize,
        limit: usize,
    },
    InvalidPlan(String),
}

struct WorkMeter {
    used: usize,
    limit: usize,
}

impl WorkMeter {
    fn new(limit: usize) -> Self {
        Self { used: 0, limit }
    }

    fn charge(&mut self, units: usize) -> Result<(), ReconcileError> {
        let next = self
            .used
            .checked_add(units)
            .ok_or(ReconcileError::WorkBudgetExceeded {
                used: self.used,
                needed: units,
                limit: self.limit,
            })?;
        if next > self.limit {
            return Err(ReconcileError::WorkBudgetExceeded {
                used: self.used,
                needed: units,
                limit: self.limit,
            });
        }
        self.used = next;
        Ok(())
    }
}

struct ValidatedScene<'a> {
    root: ControlKey,
    nodes: BTreeMap<ControlKey, &'a SceneNode>,
    children: BTreeMap<ControlKey, Vec<ControlKey>>,
    pre_order: Vec<ControlKey>,
    post_order: Vec<ControlKey>,
}

fn validate_scene<'a>(
    scene: &'a Scene,
    budget: ReconcileBudget,
    meter: &mut WorkMeter,
) -> Result<ValidatedScene<'a>, ReconcileError> {
    meter.charge(1)?;
    if scene.nodes.is_empty() {
        return Err(ReconcileError::EmptyScene);
    }
    if scene.nodes.len() > budget.max_nodes {
        return Err(ReconcileError::NodeLimitExceeded {
            count: scene.nodes.len(),
            max_nodes: budget.max_nodes,
        });
    }
    if budget.max_depth == 0 {
        return Err(ReconcileError::DepthLimitExceeded {
            key: scene.nodes[0].key,
            depth: 1,
            max_depth: budget.max_depth,
        });
    }

    let mut nodes: BTreeMap<ControlKey, &SceneNode> = BTreeMap::new();
    let mut children: BTreeMap<ControlKey, Vec<ControlKey>> = BTreeMap::new();
    let mut root: Option<ControlKey> = None;

    for node in &scene.nodes {
        meter.charge(1)?;
        if nodes.insert(node.key, node).is_some() {
            return Err(ReconcileError::DuplicateKey(node.key));
        }
        children.entry(node.key).or_default();
        if node.parent.is_none() {
            match root {
                None => root = Some(node.key),
                Some(first) => {
                    return Err(ReconcileError::MultipleRoots {
                        first,
                        extra: node.key,
                    });
                }
            }
        }
    }

    for node in &scene.nodes {
        meter.charge(1)?;
        if let Some(parent_key) = node.parent {
            if parent_key == node.key {
                return Err(ReconcileError::CycleDetected(node.key));
            }
            if !nodes.contains_key(&parent_key) {
                return Err(ReconcileError::MissingParent {
                    key: node.key,
                    parent: parent_key,
                });
            }
            children.entry(parent_key).or_default().push(node.key);
        }
    }

    // Detect cycles and compute 1-based depth for every node.
    // 0 = unvisited, 1 = visiting, 2 = visited
    let mut state: BTreeMap<ControlKey, u8> = BTreeMap::new();
    let mut depths: BTreeMap<ControlKey, usize> = BTreeMap::new();
    for node in &scene.nodes {
        if state.get(&node.key).copied().unwrap_or(0) == 2 {
            continue;
        }
        let mut chain = Vec::new();
        let mut cur = node.key;
        loop {
            meter.charge(1)?;
            let st = state.get(&cur).copied().unwrap_or(0);
            if st == 1 {
                return Err(ReconcileError::CycleDetected(cur));
            }
            if st == 2 {
                break;
            }
            state.insert(cur, 1);
            chain.push(cur);
            match nodes[&cur].parent {
                Some(p) => cur = p,
                None => break,
            }
        }
        let base_depth = if state.get(&cur).copied().unwrap_or(0) == 2 {
            depths[&cur]
        } else {
            0
        };
        let mut d = base_depth;
        for &k in chain.iter().rev() {
            d += 1;
            if d > budget.max_depth {
                return Err(ReconcileError::DepthLimitExceeded {
                    key: k,
                    depth: d,
                    max_depth: budget.max_depth,
                });
            }
            depths.insert(k, d);
            state.insert(k, 2);
        }
    }

    let root_key = match root {
        Some(r) => r,
        None => return Err(ReconcileError::CycleDetected(scene.nodes[0].key)),
    };

    if let Some(focus_key) = scene.focus {
        meter.charge(1)?;
        let focus_node = nodes
            .get(&focus_key)
            .ok_or(ReconcileError::InvalidFocusTarget(focus_key))?;
        if !focus_node.kind.is_focusable() {
            return Err(ReconcileError::NonFocusableTarget(focus_key));
        }
    }

    let mut pre_order = Vec::with_capacity(scene.nodes.len());
    let mut post_order = Vec::with_capacity(scene.nodes.len());
    collect_orders(root_key, &children, &mut pre_order, &mut post_order, meter)?;

    Ok(ValidatedScene {
        root: root_key,
        nodes,
        children,
        pre_order,
        post_order,
    })
}

fn collect_orders(
    root: ControlKey,
    children: &BTreeMap<ControlKey, Vec<ControlKey>>,
    pre_order: &mut Vec<ControlKey>,
    post_order: &mut Vec<ControlKey>,
    meter: &mut WorkMeter,
) -> Result<(), ReconcileError> {
    let mut stack: Vec<(ControlKey, bool)> = vec![(root, false)];
    while let Some((key, visited)) = stack.pop() {
        meter.charge(1)?;
        if visited {
            post_order.push(key);
        } else {
            pre_order.push(key);
            stack.push((key, true));
            if let Some(kids) = children.get(&key) {
                for &child in kids.iter().rev() {
                    stack.push((child, false));
                }
            }
        }
    }
    Ok(())
}

/// Computes the set of indices (into `seq`) that form a Longest Increasing
/// Subsequence, breaking ties deterministically.
fn lis_positions(seq: &[usize], meter: &mut WorkMeter) -> Result<BTreeSet<usize>, ReconcileError> {
    if seq.is_empty() {
        return Ok(BTreeSet::new());
    }
    let mut tails: Vec<usize> = Vec::new(); // stores indices into `seq`
    let mut prev: Vec<Option<usize>> = vec![None; seq.len()];

    for (i, &val) in seq.iter().enumerate() {
        meter.charge(1)?;
        let pos = tails.partition_point(|&idx| seq[idx] < val);
        if pos > 0 {
            prev[i] = Some(tails[pos - 1]);
        }
        if pos == tails.len() {
            tails.push(i);
        } else {
            tails[pos] = i;
        }
    }

    let mut keep = BTreeSet::new();
    let mut cur = tails.last().copied();
    while let Some(idx) = cur {
        meter.charge(1)?;
        keep.insert(idx);
        cur = prev[idx];
    }
    Ok(keep)
}

fn push_op(
    ops: &mut Vec<ChangeOp>,
    op: ChangeOp,
    budget: ReconcileBudget,
    meter: &mut WorkMeter,
) -> Result<(), ReconcileError> {
    meter.charge(1)?;
    if ops.len() >= budget.max_operations {
        return Err(ReconcileError::OperationBudgetExceeded {
            count: ops.len() + 1,
            max_operations: budget.max_operations,
        });
    }
    ops.push(op);
    Ok(())
}

/// Reconciles `prev` -> `next` under `budget`, preserving compatible state and
/// focus from `runtime`, and validates the entire [`ChangePlan`] before
/// returning it.
pub fn reconcile(
    prev: &Scene,
    next: &Scene,
    runtime: &RuntimeState,
    budget: ReconcileBudget,
) -> Result<ChangePlan, ReconcileError> {
    let mut meter = WorkMeter::new(budget.max_work);
    let prev_v = validate_scene(prev, budget, &mut meter)?;
    let next_v = validate_scene(next, budget, &mut meter)?;

    let mut ops: Vec<ChangeOp> = Vec::new();

    // 1. Kind replacements, prop updates, and compatible state preservation.
    let mut next_states: BTreeMap<ControlKey, ControlState> = BTreeMap::new();
    for &key in &next_v.pre_order {
        meter.charge(1)?;
        let next_node = next_v.nodes[&key];
        if let Some(&prev_node) = prev_v.nodes.get(&key) {
            let existing_state = runtime.states.get(&key);
            let preserved = existing_state
                .map(|s| s.is_compatible_with(next_node.kind))
                .unwrap_or(false);

            if prev_node.kind != next_node.kind {
                push_op(
                    &mut ops,
                    ChangeOp::ReplaceKind {
                        key,
                        from: prev_node.kind,
                        to: next_node.kind,
                        preserved_state: preserved,
                    },
                    budget,
                    &mut meter,
                )?;
            }
            if prev_node.props != next_node.props {
                push_op(
                    &mut ops,
                    ChangeOp::UpdateProps {
                        key,
                        props: next_node.props.clone(),
                    },
                    budget,
                    &mut meter,
                )?;
            }

            if preserved
                && let Some(st) = existing_state
                && *st != ControlState::None
            {
                next_states.insert(key, st.clone());
            }
        }
    }

    // 2. Insertions and minimal Moves in top-down pre-order of `next`.
    // Handle root replacement if root key changed.
    if prev_v.root != next_v.root && !prev_v.nodes.contains_key(&next_v.root) {
        let root_node = next_v.nodes[&next_v.root];
        push_op(
            &mut ops,
            ChangeOp::Insert {
                key: next_v.root,
                parent: None,
                index: 0,
                kind: root_node.kind,
                props: root_node.props.clone(),
            },
            budget,
            &mut meter,
        )?;
    } else if prev_v.root != next_v.root {
        let from_parent = prev_v.nodes[&next_v.root].parent;
        let from_index = from_parent
            .and_then(|p| prev_v.children[&p].iter().position(|&k| k == next_v.root))
            .unwrap_or(0);
        push_op(
            &mut ops,
            ChangeOp::Move {
                key: next_v.root,
                from_parent,
                from_index,
                to_parent: None,
                to_index: 0,
            },
            budget,
            &mut meter,
        )?;
    }

    let mut live_tree_children: BTreeMap<ControlKey, Vec<ControlKey>> = next_v
        .nodes
        .keys()
        .map(|&k| {
            let kids = prev_v.children.get(&k).cloned().unwrap_or_default();
            (k, kids)
        })
        .collect();

    for &parent_key in &next_v.pre_order {
        meter.charge(1)?;
        let next_kids = &next_v.children[&parent_key];
        if next_kids.is_empty() {
            continue;
        }

        // Collect surviving same-parent children to compute LIS over their old indices.
        let prev_kids = prev_v.children.get(&parent_key);
        let mut same_parent_old_indices: Vec<usize> = Vec::new();
        let mut same_parent_next_positions: Vec<usize> = Vec::new();

        for (next_idx, &child_key) in next_kids.iter().enumerate() {
            meter.charge(1)?;
            if let Some(prev_node) = prev_v.nodes.get(&child_key)
                && prev_node.parent == Some(parent_key)
                && let Some(pk) = prev_kids
                && let Some(old_idx) = pk.iter().position(|&k| k == child_key)
            {
                same_parent_old_indices.push(old_idx);
                same_parent_next_positions.push(next_idx);
            }
        }

        let lis_idx = lis_positions(&same_parent_old_indices, &mut meter)?;
        let mut stationary: BTreeSet<ControlKey> = BTreeSet::new();
        for (pos_in_seq, &next_pos) in same_parent_next_positions.iter().enumerate() {
            if lis_idx.contains(&pos_in_seq) {
                stationary.insert(next_kids[next_pos]);
            }
        }

        for (to_index, &child_key) in next_kids.iter().enumerate() {
            meter.charge(1)?;
            let child_node = next_v.nodes[&child_key];
            if let Some(prev_node) = prev_v.nodes.get(&child_key) {
                if !stationary.contains(&child_key) {
                    let from_index = prev_node
                        .parent
                        .and_then(|p| prev_v.children[&p].iter().position(|&k| k == child_key))
                        .unwrap_or(0);
                    if let Some(old_p) = prev_node.parent
                        && let Some(old_kids) = live_tree_children.get_mut(&old_p)
                    {
                        old_kids.retain(|&k| k != child_key);
                    }
                    let live_children = live_tree_children.entry(parent_key).or_default();
                    let live_to_index = if to_index == 0 {
                        0
                    } else {
                        let prev_sib = next_kids[to_index - 1];
                        live_children
                            .iter()
                            .position(|&k| k == prev_sib)
                            .map(|p| p + 1)
                            .unwrap_or(live_children.len())
                    };
                    live_children.insert(live_to_index, child_key);
                    push_op(
                        &mut ops,
                        ChangeOp::Move {
                            key: child_key,
                            from_parent: prev_node.parent,
                            from_index,
                            to_parent: Some(parent_key),
                            to_index: live_to_index,
                        },
                        budget,
                        &mut meter,
                    )?;
                }
            } else {
                let live_children = live_tree_children.entry(parent_key).or_default();
                let live_to_index = if to_index == 0 {
                    0
                } else {
                    let prev_sib = next_kids[to_index - 1];
                    live_children
                        .iter()
                        .position(|&k| k == prev_sib)
                        .map(|p| p + 1)
                        .unwrap_or(live_children.len())
                };
                live_children.insert(live_to_index, child_key);
                push_op(
                    &mut ops,
                    ChangeOp::Insert {
                        key: child_key,
                        parent: Some(parent_key),
                        index: live_to_index,
                        kind: child_node.kind,
                        props: child_node.props.clone(),
                    },
                    budget,
                    &mut meter,
                )?;
            }
        }
    }

    // 3. Removals in bottom-up post-order of `prev` (after moves/inserts).
    for &key in &prev_v.post_order {
        meter.charge(1)?;
        if !next_v.nodes.contains_key(&key) {
            push_op(&mut ops, ChangeOp::Remove { key }, budget, &mut meter)?;
        }
    }

    // 4. Focus resolution and preservation.
    let resolved_focus = match next.focus {
        Some(explicit) => Some(explicit),
        None => runtime.focus.filter(|k| {
            next_v
                .nodes
                .get(k)
                .map(|n| n.kind.is_focusable())
                .unwrap_or(false)
        }),
    };

    if resolved_focus != runtime.focus {
        push_op(
            &mut ops,
            ChangeOp::SetFocus {
                from: runtime.focus,
                to: resolved_focus,
            },
            budget,
            &mut meter,
        )?;
    }

    let plan = ChangePlan {
        ops,
        next_state: RuntimeState {
            states: next_states,
            focus: resolved_focus,
        },
        work_used: meter.used,
    };

    validate_plan(&prev_v, &next_v, runtime.focus, &plan, budget, &mut meter)?;

    Ok(ChangePlan {
        work_used: meter.used,
        ..plan
    })
}

fn validate_plan(
    prev_v: &ValidatedScene<'_>,
    next_v: &ValidatedScene<'_>,
    initial_focus: Option<ControlKey>,
    plan: &ChangePlan,
    budget: ReconcileBudget,
    meter: &mut WorkMeter,
) -> Result<(), ReconcileError> {
    if plan.ops.len() > budget.max_operations {
        return Err(ReconcileError::OperationBudgetExceeded {
            count: plan.ops.len(),
            max_operations: budget.max_operations,
        });
    }

    #[derive(Clone)]
    struct SimNode {
        parent: Option<ControlKey>,
        kind: ControlKind,
        props: ControlProps,
        children: Vec<ControlKey>,
    }

    let mut sim: BTreeMap<ControlKey, SimNode> = BTreeMap::new();
    for (&k, &n) in &prev_v.nodes {
        meter.charge(1)?;
        sim.insert(
            k,
            SimNode {
                parent: n.parent,
                kind: n.kind,
                props: n.props.clone(),
                children: prev_v.children[&k].clone(),
            },
        );
    }
    let mut sim_focus = initial_focus;

    for op in &plan.ops {
        meter.charge(1)?;
        match op {
            ChangeOp::Remove { key } => {
                let node = sim.get(key).ok_or_else(|| {
                    ReconcileError::InvalidPlan(format!("remove missing {key:?}"))
                })?;
                if !node.children.is_empty() {
                    return Err(ReconcileError::InvalidPlan(format!(
                        "remove non-empty {key:?}"
                    )));
                }
                let parent = node.parent;
                sim.remove(key);
                if let Some(p) = parent
                    && let Some(pnode) = sim.get_mut(&p)
                {
                    pnode.children.retain(|k| k != key);
                }
                if sim_focus == Some(*key) {
                    sim_focus = None;
                }
            }
            ChangeOp::Insert {
                key,
                parent,
                index,
                kind,
                props,
            } => {
                if sim.contains_key(key) {
                    return Err(ReconcileError::InvalidPlan(format!(
                        "insert duplicate {key:?}"
                    )));
                }
                if let Some(p) = parent {
                    let pnode = sim.get_mut(p).ok_or_else(|| {
                        ReconcileError::InvalidPlan(format!("insert missing parent {p:?}"))
                    })?;
                    if *index > pnode.children.len() {
                        return Err(ReconcileError::InvalidPlan(format!(
                            "insert index {index} out of bounds for {p:?}"
                        )));
                    }
                    pnode.children.insert(*index, *key);
                } else if *index != 0 {
                    return Err(ReconcileError::InvalidPlan(
                        "root insert must be at index 0".into(),
                    ));
                }
                sim.insert(
                    *key,
                    SimNode {
                        parent: *parent,
                        kind: *kind,
                        props: props.clone(),
                        children: Vec::new(),
                    },
                );
            }
            ChangeOp::ReplaceKind { key, from, to, .. } => {
                let node = sim.get_mut(key).ok_or_else(|| {
                    ReconcileError::InvalidPlan(format!("replace missing {key:?}"))
                })?;
                if node.kind != *from || from == to {
                    return Err(ReconcileError::InvalidPlan(format!(
                        "invalid kind replacement for {key:?}"
                    )));
                }
                node.kind = *to;
                if sim_focus == Some(*key) && !to.is_focusable() {
                    sim_focus = None;
                }
            }
            ChangeOp::UpdateProps { key, props } => {
                let node = sim.get_mut(key).ok_or_else(|| {
                    ReconcileError::InvalidPlan(format!("update missing {key:?}"))
                })?;
                node.props = props.clone();
            }
            ChangeOp::Move {
                key,
                to_parent,
                to_index,
                ..
            } => {
                let old_parent = sim
                    .get(key)
                    .ok_or_else(|| ReconcileError::InvalidPlan(format!("move missing {key:?}")))?
                    .parent;
                if let Some(op_p) = old_parent
                    && let Some(pnode) = sim.get_mut(&op_p)
                {
                    pnode.children.retain(|k| k != key);
                }
                if let Some(np) = to_parent {
                    // Check no cycle by walking ancestors of `np`.
                    let mut cur = Some(*np);
                    while let Some(c) = cur {
                        meter.charge(1)?;
                        if c == *key {
                            return Err(ReconcileError::InvalidPlan(format!(
                                "move creates cycle at {key:?}"
                            )));
                        }
                        cur = sim.get(&c).and_then(|n| n.parent);
                    }
                    let pnode = sim.get_mut(np).ok_or_else(|| {
                        ReconcileError::InvalidPlan(format!("move missing target parent {np:?}"))
                    })?;
                    let idx = (*to_index).min(pnode.children.len());
                    pnode.children.insert(idx, *key);
                }
                if let Some(node) = sim.get_mut(key) {
                    node.parent = *to_parent;
                }
            }
            ChangeOp::SetFocus { to, .. } => {
                if let Some(t) = to {
                    let node = sim.get(t).ok_or_else(|| {
                        ReconcileError::InvalidPlan(format!("focus missing {t:?}"))
                    })?;
                    if !node.kind.is_focusable() {
                        return Err(ReconcileError::InvalidPlan(format!(
                            "focus non-focusable {t:?}"
                        )));
                    }
                }
                sim_focus = *to;
            }
        }
    }

    // Verify simulated tree matches `next_v`.
    if sim.len() != next_v.nodes.len() {
        return Err(ReconcileError::InvalidPlan(format!(
            "simulated node count {} != expected {}",
            sim.len(),
            next_v.nodes.len()
        )));
    }
    for (&k, &expected) in &next_v.nodes {
        meter.charge(1)?;
        let actual = sim
            .get(&k)
            .ok_or_else(|| ReconcileError::InvalidPlan(format!("missing node {k:?} after plan")))?;
        if actual.parent != expected.parent
            || actual.kind != expected.kind
            || actual.props != expected.props
            || actual.children != next_v.children[&k]
        {
            return Err(ReconcileError::InvalidPlan(format!(
                "node {k:?} mismatch after plan"
            )));
        }
    }
    if sim_focus != plan.next_state.focus {
        return Err(ReconcileError::InvalidPlan(
            "simulated focus mismatch after plan".into(),
        ));
    }

    Ok(())
}
