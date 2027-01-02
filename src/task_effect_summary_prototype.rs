//! Isolated, dependency-free, safe-Rust prototype for transitive task-purity and
//! effect-summary analysis over an explicitly supplied checked task graph (#459).
//!
//! **Proposal-only.** This module is not wired into `src/lib.rs`, the parser, the
//! checker, or the interpreter. It adds no source syntax, runtime caching, external
//! I/O, or host capabilities, and it never executes tasks.
//!
//! # Scope and trust assumptions
//!
//! - Input consists of caller-supplied [`TaskNode`] metadata describing each task's
//!   identifier, optional local [`EffectSet`], and declared callee identifiers.
//! - The analyzer **trusts** supplied metadata and does **not** independently prove
//!   runtime purity, check task bodies, or guarantee safe memoization (compare #276,
//!   which remains separate and disabled by default).
//! - Local value computation and private frame reads/writes are modeled as pure.
//!   User interaction (`UserInput`, `UserOutput`), explicit observable failure
//!   (`ExplicitFailure`), and reserved external capability descriptors
//!   (`ExternalCapability`) are modeled as observable/non-pure effects.
//! - Unknown callees and missing metadata (`local_effects: None`) never classify
//!   as [`Purity::Pure`]; they propagate uncertainty conservatively as
//!   [`Purity::Unknown`]. Known observable effects take precedence for [`Purity`]
//!   ([`Purity::Impure`]), while uncertainty flags remain preserved separately.
//! - Direct and indirect recursive cycles are rejected with a deterministic directed
//!   cycle witness (`AnalysisError::CycleDetected`), matching ViLok's existing
//!   parser rule.
//!
//! # Why this module is self-contained
//!
//! ViLok's existing call-graph checker (`src/checker.rs`) and parser cycle check
//! (`src/engine/parser.rs`) are private to their modules, and related prototypes
//! (`pure_task_memo_prototype`, `task_perf_report_prototype`,
//! `reachability_diag_prototype`) are isolated `#[path]` test harnesses not exported
//! from `src/lib.rs`. Keeping this prototype standalone avoids coupling to internal
//! engine code or unrelated proposals and keeps `Cargo.lock` dependency-free.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;

/// Default maximum number of task declarations (aligned with `CheckerLimits::max_tasks`).
pub const DEFAULT_MAX_TASKS: usize = 512;
/// Default maximum number of declared call edges before deduplication
/// (aligned with `CheckerLimits::max_call_edges`).
pub const DEFAULT_MAX_EDGES: usize = 16_384;
/// Default maximum UTF-8 bytes for one task or callee identifier
/// (aligned with `CheckerLimits::max_name_bytes`).
pub const DEFAULT_MAX_NAME_BYTES: usize = 128;
/// Default maximum UTF-8 bytes across all task and callee identifiers, including
/// duplicates (aligned with `CheckerLimits::max_total_name_bytes`).
pub const DEFAULT_MAX_TOTAL_NAME_BYTES: usize = 1024 * 1024;
/// Default maximum active DFS traversal stack depth
/// (aligned with `CheckerLimits::max_call_depth`).
///
/// Note: active DFS stack depth is **not** equivalent to the graph's longest
/// dependency-chain depth, because a node visited and finalized via a shorter
/// path in canonical order is not re-entered via a longer path.
pub const DEFAULT_MAX_TRAVERSAL_DEPTH: usize = 256;
/// Default maximum total logical work steps charged by the analyzer
/// (aligned with `CheckerLimits::max_graph_visits`).
pub const DEFAULT_MAX_WORK_STEPS: usize = 100_000;
/// Default maximum estimated output bytes across all emitted summaries.
pub const DEFAULT_MAX_OUTPUT_BYTES: usize = 1024 * 1024;
/// Fixed byte overhead charged per emitted [`TaskSummary`] in output-size accounting.
pub const FIXED_SUMMARY_BYTES: usize = 32;

/// Non-empty UTF-8 identifier for a task. Ordered lexicographically.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(pub String);

impl TaskId {
    /// Creates a new identifier wrapper without mutating or normalizing the text.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Borrows the identifier text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Individual local effect categories modeled by this prototype.
///
/// Observable variants are ordered in fixed priority order for deterministic
/// first-reason selection: `UserInput`, `UserOutput`, `ExplicitFailure`,
/// `ExternalCapability`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LocalEffect {
    /// Pure local arithmetic, text, collection, or record computation.
    ValueCompute,
    /// Read from a task's private local frame (pure in this model).
    LocalStateRead,
    /// Write to a task's private local frame (pure in this model).
    LocalStateWrite,
    /// Interactive user input (e.g. `ask`). Observable and non-pure.
    UserInput,
    /// User-visible output (e.g. `show`). Observable and non-pure.
    UserOutput,
    /// Explicit observable failure path (e.g. `fail with`). Non-pure.
    ExplicitFailure,
    /// Reserved descriptor for future/disabled host capability. Non-pure; never granted.
    ExternalCapability,
}

impl LocalEffect {
    const fn bit(self) -> u8 {
        match self {
            Self::ValueCompute => 1 << 0,
            Self::LocalStateRead => 1 << 1,
            Self::LocalStateWrite => 1 << 2,
            Self::UserInput => 1 << 3,
            Self::UserOutput => 1 << 4,
            Self::ExplicitFailure => 1 << 5,
            Self::ExternalCapability => 1 << 6,
        }
    }

    /// Returns `true` for effects that make a task non-pure under this model.
    #[must_use]
    pub const fn is_observable(self) -> bool {
        matches!(
            self,
            Self::UserInput | Self::UserOutput | Self::ExplicitFailure | Self::ExternalCapability
        )
    }
}

impl fmt::Display for LocalEffect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ValueCompute => "value_compute",
            Self::LocalStateRead => "local_state_read",
            Self::LocalStateWrite => "local_state_write",
            Self::UserInput => "user_input",
            Self::UserOutput => "user_output",
            Self::ExplicitFailure => "explicit_failure",
            Self::ExternalCapability => "external_capability",
        })
    }
}

/// Fixed priority order for selecting the first observable effect inside a task.
const OBSERVABLE_PRIORITY: [LocalEffect; 4] = [
    LocalEffect::UserInput,
    LocalEffect::UserOutput,
    LocalEffect::ExplicitFailure,
    LocalEffect::ExternalCapability,
];

/// Compact fixed-size bitset of [`LocalEffect`] values (`u8`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectSet(u8);

impl EffectSet {
    /// No recorded effects.
    pub const EMPTY: Self = Self(0);

    /// Single-effect set.
    #[must_use]
    pub const fn single(effect: LocalEffect) -> Self {
        Self(effect.bit())
    }

    /// Builds a set from an iterator of effects.
    #[must_use]
    pub fn from_effects(effects: impl IntoIterator<Item = LocalEffect>) -> Self {
        let mut set = Self::EMPTY;
        for effect in effects {
            set.insert(effect);
        }
        set
    }

    /// Inserts `effect` into this set.
    pub const fn insert(&mut self, effect: LocalEffect) {
        self.0 |= effect.bit();
    }

    /// Returns the union of two effect sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Returns `true` if `effect` is present.
    #[must_use]
    pub const fn contains(self, effect: LocalEffect) -> bool {
        (self.0 & effect.bit()) != 0
    }

    /// Returns `true` if no effects are recorded.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns the raw bitmask for inspection and compact equality checks.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Returns `true` if at least one observable effect is present.
    #[must_use]
    pub const fn has_observable(self) -> bool {
        const OBSERVABLE_MASK: u8 = LocalEffect::UserInput.bit()
            | LocalEffect::UserOutput.bit()
            | LocalEffect::ExplicitFailure.bit()
            | LocalEffect::ExternalCapability.bit();
        (self.0 & OBSERVABLE_MASK) != 0
    }

    /// Returns the highest-priority observable effect present, if any.
    #[must_use]
    pub const fn first_observable(self) -> Option<LocalEffect> {
        let mut i = 0;
        while i < OBSERVABLE_PRIORITY.len() {
            let effect = OBSERVABLE_PRIORITY[i];
            if self.contains(effect) {
                return Some(effect);
            }
            i += 1;
        }
        None
    }
}

/// Caller-supplied description of one checked task in the graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskNode {
    /// Unique non-empty task identifier.
    pub id: TaskId,
    /// Local effects for this task, or `None` when metadata is missing.
    pub local_effects: Option<EffectSet>,
    /// Declared direct callee identifiers (duplicates are counted against edge
    /// and byte limits before deduplication).
    pub callees: Vec<TaskId>,
}

impl TaskNode {
    /// Constructs a task node with known local effects.
    #[must_use]
    pub fn with_effects(id: impl Into<String>, effects: EffectSet, callees: Vec<TaskId>) -> Self {
        Self {
            id: TaskId::new(id),
            local_effects: Some(effects),
            callees,
        }
    }

    /// Constructs a task node whose local effect metadata is missing.
    #[must_use]
    pub fn with_missing_metadata(id: impl Into<String>, callees: Vec<TaskId>) -> Self {
        Self {
            id: TaskId::new(id),
            local_effects: None,
            callees,
        }
    }
}

/// Conservative three-state purity classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Purity {
    /// No known observable effects and no unresolved metadata or callees.
    Pure,
    /// At least one known direct or transitive observable effect.
    /// Known impurity takes precedence over uncertainty.
    Impure,
    /// No known observable effect, but missing metadata or an unresolved callee
    /// prevents a sound purity conclusion.
    Unknown,
}

/// Deterministic, bounded explanation for why a task is not [`Purity::Pure`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NonPureReason {
    /// The task directly declares an observable effect.
    DirectEffect { effect: LocalEffect },
    /// The task inherits an observable effect from a transitive callee.
    InheritedEffect {
        /// Immediate resolved callee through which the reason propagated.
        via: TaskId,
        /// Actual task that declared the observable effect.
        source: TaskId,
        /// Highest-priority observable effect on `source` along the selected branch.
        effect: LocalEffect,
    },
    /// Local effect metadata is missing on this task (`via: None`) or a callee.
    MissingMetadata {
        /// Task whose metadata is missing.
        source: TaskId,
        /// Immediate resolved callee through which the reason propagated, if inherited.
        via: Option<TaskId>,
    },
    /// A declared callee is not present in the task graph.
    UnknownCallee {
        /// Task containing the unresolved call.
        caller: TaskId,
        /// Missing callee identifier.
        callee: TaskId,
        /// Immediate resolved callee through which the reason propagated, if inherited.
        via: Option<TaskId>,
    },
}

impl NonPureReason {
    fn byte_len(&self) -> Option<usize> {
        match self {
            Self::DirectEffect { .. } => Some(0),
            Self::InheritedEffect { via, source, .. } => via.0.len().checked_add(source.0.len()),
            Self::MissingMetadata { source, via } => source
                .0
                .len()
                .checked_add(via.as_ref().map_or(0, |id| id.0.len())),
            Self::UnknownCallee {
                caller,
                callee,
                via,
            } => caller
                .0
                .len()
                .checked_add(callee.0.len())
                .and_then(|n| n.checked_add(via.as_ref().map_or(0, |id| id.0.len()))),
        }
    }
}

/// Summary produced for one validated task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskSummary {
    /// Canonical task identifier.
    pub id: TaskId,
    /// Conservative purity classification.
    pub purity: Purity,
    /// Directly declared local effects (`None` when metadata is missing).
    pub local_effects: Option<EffectSet>,
    /// Union of known local and transitive effects.
    pub transitive_effects: EffectSet,
    /// `true` if this task or any transitive callee has missing metadata.
    pub has_missing_metadata: bool,
    /// `true` if this task or any transitive callee calls an unknown task.
    pub has_unknown_callee: bool,
    /// Deterministic first reason explaining a non-pure classification.
    /// Always `None` iff `purity == Purity::Pure`.
    pub first_reason: Option<NonPureReason>,
}

/// Complete deterministic output of a successful analysis run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalysisReport {
    /// Task summaries sorted lexicographically by [`TaskId`].
    pub summaries: Vec<TaskSummary>,
    /// Number of tasks analyzed.
    pub tasks_analyzed: usize,
    /// Number of unique resolved directed edges inspected during DFS.
    pub edges_traversed: usize,
    /// Exact logical work steps charged during this run.
    pub work_used: usize,
    /// Estimated output size in bytes accounted against `max_output_bytes`.
    pub output_bytes: usize,
}

/// Host-controlled inclusive resource limits for one analysis run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnalyzerLimits {
    /// Maximum number of task declarations.
    pub max_tasks: usize,
    /// Maximum number of declared call edges (including duplicates before dedup).
    pub max_edges: usize,
    /// Maximum UTF-8 bytes in any single task or callee identifier.
    pub max_name_bytes: usize,
    /// Maximum UTF-8 bytes across all task and callee identifiers, including duplicates.
    pub max_total_name_bytes: usize,
    /// Maximum active DFS traversal stack depth (not equal to longest chain depth).
    pub max_traversal_depth: usize,
    /// Maximum total logical work steps charged.
    pub max_work_steps: usize,
    /// Maximum estimated bytes for emitted summaries.
    pub max_output_bytes: usize,
}

impl Default for AnalyzerLimits {
    fn default() -> Self {
        Self {
            max_tasks: DEFAULT_MAX_TASKS,
            max_edges: DEFAULT_MAX_EDGES,
            max_name_bytes: DEFAULT_MAX_NAME_BYTES,
            max_total_name_bytes: DEFAULT_MAX_TOTAL_NAME_BYTES,
            max_traversal_depth: DEFAULT_MAX_TRAVERSAL_DEPTH,
            max_work_steps: DEFAULT_MAX_WORK_STEPS,
            max_output_bytes: DEFAULT_MAX_OUTPUT_BYTES,
        }
    }
}

/// Typed failure returned when analysis cannot produce a sound complete report.
///
/// No partial summaries are ever returned on error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnalysisError {
    /// A task or callee identifier was empty.
    EmptyIdentifier {
        /// Task index (0-based in input slice) where the empty identifier appeared.
        task_index: usize,
        /// `true` if the empty identifier was in `callees`; `false` if it was `TaskNode::id`.
        is_callee: bool,
    },
    /// Two task declarations shared the same identifier.
    DuplicateTask { task: TaskId },
    /// A direct or indirect recursive call cycle was detected.
    ///
    /// `path` is a valid directed cycle witness where every consecutive pair is a
    /// real edge in the input graph and `path.first() == path.last()`.
    CycleDetected { path: Vec<TaskId> },
    /// Input task count exceeded `limits.max_tasks`.
    TaskLimitExceeded { count: usize, max: usize },
    /// Total declared edge count (including duplicates) exceeded `limits.max_edges`.
    EdgeLimitExceeded { count: usize, max: usize },
    /// One identifier exceeded `limits.max_name_bytes`.
    NameByteLimitExceeded { len: usize, max: usize },
    /// Sum of all identifier bytes exceeded `limits.max_total_name_bytes`.
    TotalNameByteLimitExceeded { total: usize, max: usize },
    /// Active DFS stack depth exceeded `limits.max_traversal_depth`.
    TraversalDepthExceeded { depth: usize, max: usize },
    /// Total logical work steps exceeded `limits.max_work_steps` (or overflowed `usize`).
    WorkLimitExceeded { used: usize, max: usize },
    /// Estimated output size exceeded `limits.max_output_bytes` (or overflowed `usize`).
    OutputByteLimitExceeded { needed: usize, max: usize },
}

impl AnalysisError {
    /// Returns `true` for host resource-limit failures, which a program's `try`
    /// block must not suppress under ViLok's failure policy.
    #[must_use]
    pub const fn is_uncatchable(&self) -> bool {
        matches!(
            self,
            Self::TaskLimitExceeded { .. }
                | Self::EdgeLimitExceeded { .. }
                | Self::NameByteLimitExceeded { .. }
                | Self::TotalNameByteLimitExceeded { .. }
                | Self::TraversalDepthExceeded { .. }
                | Self::WorkLimitExceeded { .. }
                | Self::OutputByteLimitExceeded { .. }
        )
    }
}

impl fmt::Display for AnalysisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyIdentifier {
                task_index,
                is_callee,
            } => {
                let role = if *is_callee { "callee" } else { "task" };
                write!(
                    f,
                    "Empty {role} identifier at input task index {task_index}."
                )
            }
            Self::DuplicateTask { task } => {
                write!(f, "Task '{task}' is declared more than once.")
            }
            Self::CycleDetected { path } => {
                let rendered = path
                    .iter()
                    .map(TaskId::as_str)
                    .collect::<Vec<_>>()
                    .join(" -> ");
                write!(f, "Recursive task call cycle detected: {rendered}.")
            }
            Self::TaskLimitExceeded { count, max } => {
                write!(f, "Task count {count} exceeds max_tasks ({max}).")
            }
            Self::EdgeLimitExceeded { count, max } => {
                write!(f, "Declared edge count {count} exceeds max_edges ({max}).")
            }
            Self::NameByteLimitExceeded { len, max } => {
                write!(f, "Identifier length {len} exceeds max_name_bytes ({max}).")
            }
            Self::TotalNameByteLimitExceeded { total, max } => {
                write!(
                    f,
                    "Total identifier bytes {total} exceeds max_total_name_bytes ({max})."
                )
            }
            Self::TraversalDepthExceeded { depth, max } => {
                write!(
                    f,
                    "Active DFS traversal depth {depth} exceeds max_traversal_depth ({max})."
                )
            }
            Self::WorkLimitExceeded { used, max } => {
                write!(f, "Work step {used} exceeds max_work_steps ({max}).")
            }
            Self::OutputByteLimitExceeded { needed, max } => {
                write!(
                    f,
                    "Estimated output size {needed} bytes exceeds max_output_bytes ({max})."
                )
            }
        }
    }
}

impl std::error::Error for AnalysisError {}

struct WorkMeter {
    used: usize,
    max: usize,
}

impl WorkMeter {
    fn new(max: usize) -> Self {
        Self { used: 0, max }
    }

    fn charge(&mut self, steps: usize) -> Result<(), AnalysisError> {
        let next = self
            .used
            .checked_add(steps)
            .ok_or(AnalysisError::WorkLimitExceeded {
                used: self.used,
                max: self.max,
            })?;
        if next > self.max {
            return Err(AnalysisError::WorkLimitExceeded {
                used: next,
                max: self.max,
            });
        }
        self.used = next;
        Ok(())
    }
}

struct IndexedTask {
    id: TaskId,
    local_effects: Option<EffectSet>,
    resolved_callees: Vec<usize>,
    first_unknown_callee: Option<TaskId>,
}

struct DfsFrame {
    node: usize,
    next_edge: usize,
}

/// Validates and checks identifier length and cumulative byte budget.
fn account_identifier(
    id: &TaskId,
    task_index: usize,
    is_callee: bool,
    total_name_bytes: &mut usize,
    limits: AnalyzerLimits,
) -> Result<(), AnalysisError> {
    if id.0.is_empty() {
        return Err(AnalysisError::EmptyIdentifier {
            task_index,
            is_callee,
        });
    }
    let len = id.0.len();
    if len > limits.max_name_bytes {
        return Err(AnalysisError::NameByteLimitExceeded {
            len,
            max: limits.max_name_bytes,
        });
    }
    let next_total =
        total_name_bytes
            .checked_add(len)
            .ok_or(AnalysisError::TotalNameByteLimitExceeded {
                total: *total_name_bytes,
                max: limits.max_total_name_bytes,
            })?;
    if next_total > limits.max_total_name_bytes {
        return Err(AnalysisError::TotalNameByteLimitExceeded {
            total: next_total,
            max: limits.max_total_name_bytes,
        });
    }
    *total_name_bytes = next_total;
    Ok(())
}

/// Computes the estimated output byte size for one summary using checked arithmetic.
fn add_summary_bytes(
    total: &mut usize,
    summary: &TaskSummary,
    max: usize,
) -> Result<(), AnalysisError> {
    let reason_bytes = match &summary.first_reason {
        Some(reason) => reason
            .byte_len()
            .ok_or(AnalysisError::OutputByteLimitExceeded {
                needed: *total,
                max,
            })?,
        None => 0,
    };
    let entry_bytes = FIXED_SUMMARY_BYTES
        .checked_add(summary.id.0.len())
        .and_then(|n| n.checked_add(reason_bytes))
        .ok_or(AnalysisError::OutputByteLimitExceeded {
            needed: *total,
            max,
        })?;
    let next = total
        .checked_add(entry_bytes)
        .ok_or(AnalysisError::OutputByteLimitExceeded {
            needed: *total,
            max,
        })?;
    if next > max {
        return Err(AnalysisError::OutputByteLimitExceeded { needed: next, max });
    }
    *total = next;
    Ok(())
}

/// Builds a summary for `node` once all of its resolved callees are finalized.
fn finalize_task(
    task: &IndexedTask,
    summaries: &[Option<TaskSummary>],
    meter: &mut WorkMeter,
) -> Result<TaskSummary, AnalysisError> {
    let mut transitive_effects = task.local_effects.unwrap_or(EffectSet::EMPTY);
    let mut has_missing_metadata = task.local_effects.is_none();
    let mut has_unknown_callee = task.first_unknown_callee.is_some();

    let mut inherited_effect: Option<(TaskId, TaskId, LocalEffect)> = None;
    let mut inherited_uncertainty: Option<NonPureReason> = None;

    // `task.resolved_callees` is sorted by canonical ascending `TaskId` order.
    for &callee_idx in &task.resolved_callees {
        meter.charge(1)?;
        let callee = summaries[callee_idx]
            .as_ref()
            .expect("callee summary finalized before caller in DFS post-order");

        transitive_effects = transitive_effects.union(callee.transitive_effects);
        has_missing_metadata |= callee.has_missing_metadata;
        has_unknown_callee |= callee.has_unknown_callee;

        if let Some(reason) = &callee.first_reason {
            match reason {
                NonPureReason::DirectEffect { effect } if inherited_effect.is_none() => {
                    inherited_effect = Some((callee.id.clone(), callee.id.clone(), *effect));
                }
                NonPureReason::InheritedEffect { source, effect, .. }
                    if inherited_effect.is_none() =>
                {
                    inherited_effect = Some((callee.id.clone(), source.clone(), *effect));
                }
                NonPureReason::MissingMetadata { source, .. }
                    if inherited_uncertainty.is_none() =>
                {
                    inherited_uncertainty = Some(NonPureReason::MissingMetadata {
                        source: source.clone(),
                        via: Some(callee.id.clone()),
                    });
                }
                NonPureReason::UnknownCallee {
                    caller,
                    callee: missing,
                    ..
                } if inherited_uncertainty.is_none() => {
                    inherited_uncertainty = Some(NonPureReason::UnknownCallee {
                        caller: caller.clone(),
                        callee: missing.clone(),
                        via: Some(callee.id.clone()),
                    });
                }
                _ => {}
            }
        }
    }

    // Known observable impurity takes precedence over uncertainty.
    // Direct reasons take precedence over inherited reasons.
    let (purity, first_reason) =
        if let Some(direct) = task.local_effects.and_then(EffectSet::first_observable) {
            (
                Purity::Impure,
                Some(NonPureReason::DirectEffect { effect: direct }),
            )
        } else if let Some((via, source, effect)) = inherited_effect {
            (
                Purity::Impure,
                Some(NonPureReason::InheritedEffect {
                    via,
                    source,
                    effect,
                }),
            )
        } else if task.local_effects.is_none() {
            (
                Purity::Unknown,
                Some(NonPureReason::MissingMetadata {
                    source: task.id.clone(),
                    via: None,
                }),
            )
        } else if let Some(missing) = &task.first_unknown_callee {
            (
                Purity::Unknown,
                Some(NonPureReason::UnknownCallee {
                    caller: task.id.clone(),
                    callee: missing.clone(),
                    via: None,
                }),
            )
        } else if let Some(reason) = inherited_uncertainty {
            (Purity::Unknown, Some(reason))
        } else {
            // Guard: if a resolved callee was both Impure and Uncertain, its `first_reason`
            // holds its impurity witness rather than its uncertainty witness.
            // We never reach this branch without a known witness unless a callee combined
            // both impurity and uncertainty — in which case `inherited_effect` was already
            // `Some(...)` above.
            debug_assert!(!has_missing_metadata && !has_unknown_callee);
            (Purity::Pure, None)
        };

    Ok(TaskSummary {
        id: task.id.clone(),
        purity,
        local_effects: task.local_effects,
        transitive_effects,
        has_missing_metadata,
        has_unknown_callee,
        first_reason,
    })
}

/// Analyzes an explicitly supplied immutable slice of checked task descriptors and
/// returns deterministic, bounded purity and effect summaries.
///
/// The analyzer does not mutate `tasks`, execute tasks, perform I/O, or grant any
/// capability. Any validation, cycle, or resource-limit failure returns `Err` with
/// no partial summaries.
pub fn analyze_task_effects(
    tasks: &[TaskNode],
    limits: AnalyzerLimits,
) -> Result<AnalysisReport, AnalysisError> {
    if tasks.len() > limits.max_tasks {
        return Err(AnalysisError::TaskLimitExceeded {
            count: tasks.len(),
            max: limits.max_tasks,
        });
    }
    if tasks.is_empty() {
        return Ok(AnalysisReport {
            summaries: Vec::new(),
            tasks_analyzed: 0,
            edges_traversed: 0,
            work_used: 0,
            output_bytes: 0,
        });
    }

    let mut meter = WorkMeter::new(limits.max_work_steps);
    let mut total_name_bytes = 0usize;
    let mut declared_edges = 0usize;

    // Pass 1: validate identifiers, byte caps, declared edge count, and duplicates.
    // Using BTreeMap guarantees canonical ascending TaskId ordering independent of
    // input declaration order.
    let mut canonical_map: BTreeMap<&str, usize> = BTreeMap::new();
    for (input_index, task) in tasks.iter().enumerate() {
        meter.charge(1)?;
        account_identifier(&task.id, input_index, false, &mut total_name_bytes, limits)?;
        if canonical_map.contains_key(task.id.as_str()) {
            return Err(AnalysisError::DuplicateTask {
                task: task.id.clone(),
            });
        }
        canonical_map.insert(task.id.as_str(), input_index);

        for callee in &task.callees {
            let next_edges =
                declared_edges
                    .checked_add(1)
                    .ok_or(AnalysisError::EdgeLimitExceeded {
                        count: declared_edges,
                        max: limits.max_edges,
                    })?;
            if next_edges > limits.max_edges {
                return Err(AnalysisError::EdgeLimitExceeded {
                    count: next_edges,
                    max: limits.max_edges,
                });
            }
            declared_edges = next_edges;
            meter.charge(1)?;
            account_identifier(callee, input_index, true, &mut total_name_bytes, limits)?;
        }
    }

    // Assign dense canonical indices 0..V in ascending TaskId order, reusing
    // `canonical_map` in place by replacing input indices with canonical indices.
    let mut input_order: Vec<usize> = Vec::with_capacity(canonical_map.len());
    let mut indexed_tasks: Vec<IndexedTask> = Vec::with_capacity(canonical_map.len());
    for (canonical_idx, input_slot) in canonical_map.values_mut().enumerate() {
        let input_idx = *input_slot;
        *input_slot = canonical_idx;
        input_order.push(input_idx);
        let raw = &tasks[input_idx];
        indexed_tasks.push(IndexedTask {
            id: raw.id.clone(),
            local_effects: raw.local_effects,
            resolved_callees: Vec::new(),
            first_unknown_callee: None,
        });
    }

    // Populate canonical sorted deduplicated adjacency lists and lexicographically
    // smallest unknown callee per task.
    for (canonical_idx, &input_idx) in input_order.iter().enumerate() {
        let raw = &tasks[input_idx];
        let mut resolved = Vec::new();
        let mut first_unknown: Option<TaskId> = None;
        for callee in &raw.callees {
            if let Some(&target_idx) = canonical_map.get(callee.as_str()) {
                resolved.push(target_idx);
            } else if first_unknown
                .as_ref()
                .is_none_or(|current| callee < current)
            {
                first_unknown = Some(callee.clone());
            }
        }
        resolved.sort_unstable();
        resolved.dedup();
        indexed_tasks[canonical_idx].resolved_callees = resolved;
        indexed_tasks[canonical_idx].first_unknown_callee = first_unknown;
    }

    let task_count = indexed_tasks.len();
    // Global three-color state: 0 = unvisited, 1 = visiting (on stack), 2 = done.
    let mut color = vec![0u8; task_count];
    let mut summaries: Vec<Option<TaskSummary>> = vec![None; task_count];
    let mut stack: Vec<DfsFrame> = Vec::new();
    let mut edges_traversed = 0usize;

    // Pass 2: iterative DFS in canonical TaskId order with bottom-up propagation.
    for root in 0..task_count {
        if color[root] != 0 {
            continue;
        }
        if limits.max_traversal_depth == 0 {
            return Err(AnalysisError::TraversalDepthExceeded {
                depth: 1,
                max: limits.max_traversal_depth,
            });
        }
        meter.charge(1)?;
        color[root] = 1;
        stack.push(DfsFrame {
            node: root,
            next_edge: 0,
        });

        while let Some(frame) = stack.last_mut() {
            let current = frame.node;
            if frame.next_edge < indexed_tasks[current].resolved_callees.len() {
                let callee = indexed_tasks[current].resolved_callees[frame.next_edge];
                frame.next_edge += 1;
                meter.charge(1)?;
                edges_traversed =
                    edges_traversed
                        .checked_add(1)
                        .ok_or(AnalysisError::WorkLimitExceeded {
                            used: edges_traversed,
                            max: limits.max_work_steps,
                        })?;

                match color[callee] {
                    0 => {
                        let next_depth = stack.len().checked_add(1).ok_or(
                            AnalysisError::TraversalDepthExceeded {
                                depth: stack.len(),
                                max: limits.max_traversal_depth,
                            },
                        )?;
                        if next_depth > limits.max_traversal_depth {
                            return Err(AnalysisError::TraversalDepthExceeded {
                                depth: next_depth,
                                max: limits.max_traversal_depth,
                            });
                        }
                        meter.charge(1)?;
                        color[callee] = 1;
                        stack.push(DfsFrame {
                            node: callee,
                            next_edge: 0,
                        });
                    }
                    1 => {
                        let start = stack
                            .iter()
                            .position(|active| active.node == callee)
                            .expect("visiting node must be present on active DFS stack");
                        let mut path = Vec::with_capacity(stack.len() - start + 1);
                        for active in &stack[start..] {
                            path.push(indexed_tasks[active.node].id.clone());
                        }
                        path.push(indexed_tasks[callee].id.clone());
                        return Err(AnalysisError::CycleDetected { path });
                    }
                    _ => {
                        // Already finalized (diamond/shared dependency); do not re-traverse.
                    }
                }
            } else {
                stack.pop();
                let summary = finalize_task(&indexed_tasks[current], &summaries, &mut meter)?;
                summaries[current] = Some(summary);
                color[current] = 2;
            }
        }
    }

    // Pass 3: collect canonical output summaries and enforce output byte budget.
    let mut output = Vec::with_capacity(task_count);
    let mut output_bytes = 0usize;
    for slot in summaries {
        meter.charge(1)?;
        let summary = slot.expect("every task finalized before report emission");
        add_summary_bytes(&mut output_bytes, &summary, limits.max_output_bytes)?;
        output.push(summary);
    }

    Ok(AnalysisReport {
        tasks_analyzed: output.len(),
        summaries: output,
        edges_traversed,
        work_used: meter.used,
        output_bytes,
    })
}
