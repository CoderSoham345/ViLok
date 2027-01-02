# Transitive Task-Purity and Effect-Summary Analyzer (Proposal #459)

**Status:** Isolated proposal only (`src/task_effect_summary_prototype.rs` and
`tests/task_effect_summary_prototype.rs`). Not connected to `src/lib.rs`, the parser,
the checker, or the interpreter. No source syntax, permissions, runtime caching, or
dependencies are changed.

## Overview

Given an immutable slice of checked task descriptors (`TaskNode`), the analyzer
computes deterministic purity and effect summaries for every declared task by
propagating local effects and uncertainty transitively across calls.

It relates to the purity questions raised in #276 (bounded pure task memoization,
disabled by default in `src/pure_task_memo_prototype.rs`), but does **not** implement
memoization, execute tasks, or prove runtime purity independently.

## Input and output model

- **Input:** `&[TaskNode]`, where each `TaskNode` supplies:
  - `id: TaskId` (non-empty UTF-8 identifier, ordered lexicographically)
  - `local_effects: Option<EffectSet>` (`None` represents missing metadata)
  - `callees: Vec<TaskId>` (declared direct calls)
- **`EffectSet`:** compact `u8` bitset distinguishing:
  - Pure local operations: `ValueCompute`, `LocalStateRead`, `LocalStateWrite`
  - Observable non-pure effects: `UserInput`, `UserOutput`, `ExplicitFailure`,
    `ExternalCapability` (reserved descriptor; never granted)
- **Output:** `AnalysisReport` containing `summaries` sorted by `TaskId`, plus
  `tasks_analyzed`, `edges_traversed`, `work_used`, and `output_bytes`.

## Purity definitions

- **`Pure`:** no known direct or transitive observable effect, no missing metadata,
  and no unresolved callee reachable from the task.
- **`Impure`:** at least one known direct or transitive observable effect. Known
  impurity takes precedence over uncertainty; `has_missing_metadata` and
  `has_unknown_callee` remain tracked separately.
- **`Unknown`:** no known observable effect, but missing metadata or an unresolved
  callee prevents a sound purity conclusion.

Missing metadata and unresolved callees are **never** treated as pure.

## Assumptions about supplied metadata

The analyzer trusts the caller-supplied `TaskNode` graph and `EffectSet` flags. It
does not inspect task bodies, validate runtime behavior, or prove general program
purity or memoization safety.

## Graph traversal and propagation algorithm

1. **Validate and canonically index:** check `max_tasks`, identifier non-emptiness,
   `max_name_bytes`, `max_total_name_bytes` (including duplicate callee IDs),
   `max_edges` (before deduplication), and duplicate task declarations using a
   `BTreeMap`. Assign dense indices `0..V` in ascending `TaskId` order.
2. **Canonical adjacency construction:** sort and deduplicate resolved callee indices
   per task; retain only the lexicographically smallest unknown callee per task.
3. **Iterative three-color DFS:** walk roots `0..V` and callees in ascending
   canonical index order using an explicit stack (`0 = unvisited`, `1 = visiting`,
   `2 = done`). Each task is finalized **once** in post-order; shared/diamond
   dependencies hit state `2` and are never re-traversed.
4. **Bottom-up propagation:** on pop, compute `TaskSummary` by unioning `EffectSet`
   bitsets and uncertainty flags from finalized callees and selecting the
   deterministic `first_reason`.
5. **Output accounting:** emit summaries in ascending `TaskId` order and enforce
   `max_output_bytes`.

## Deterministic first-reason selection

Every non-pure task carries a bounded `NonPureReason` (never an unbounded call path)
that agrees strictly with `purity`:

1. **Direct observable effect** (`DirectEffect { effect }`), using fixed priority:
   `UserInput` → `UserOutput` → `ExplicitFailure` → `ExternalCapability`.
2. **Inherited observable effect** (`InheritedEffect { via, source, effect }`), from
   the first `Impure` resolved callee in ascending `TaskId` order, preserving that
   callee's `source` and `effect`.
3. **Direct missing metadata** (`MissingMetadata { source: task, via: None }`).
4. **Direct unknown callee** (`UnknownCallee { caller: task, callee, via: None }`),
   choosing the lexicographically smallest unknown callee.
5. **Inherited uncertainty** (`MissingMetadata` or `UnknownCallee` with
   `via: Some(callee)`), from the first `Unknown` resolved callee in ascending
   `TaskId` order.

Because nodes, callees, and unknown identifiers are ordered canonically, results and
reasons are identical across all input declaration and callee order permutations.

## Cycle rejection policy

Direct self-loops and indirect cycles are rejected immediately with
`AnalysisError::CycleDetected { path }`, consistent with ViLok's existing parser rule.
The witness `path` is sliced directly from the active DFS stack with the back-edge
target appended, so every consecutive pair is a real directed edge and
`path.first() == path.last()`. Canonical traversal order makes the witness
deterministic.

## Resource limits and accounting

Defaults align with `CheckerLimits` in `src/checker.rs`:

| Limit | Default | What it bounds |
| --- | --- | --- |
| `max_tasks` | `512` | Declared task count |
| `max_edges` | `16_384` | Declared call edges (before deduplication) |
| `max_name_bytes` | `128` | Single task or callee UTF-8 byte length |
| `max_total_name_bytes` | `1_048_576` | Sum of all task and callee identifier bytes, including duplicates |
| `max_traversal_depth` | `256` | Active DFS stack depth |
| `max_work_steps` | `100_000` | Logical work counter (checked arithmetic) |
| `max_output_bytes` | `1_048_576` | Logical output-size estimate (`FIXED_SUMMARY_BYTES` + task ID and witness ID bytes per summary); **not** actual heap memory consumption |

All limits are inclusive.

- **Active DFS depth vs. longest chain depth:** `max_traversal_depth` bounds the
  active DFS stack during the canonical-order walk. It is **not** equivalent to the
  longest dependency chain in the graph, because a task finalized earlier via a
  shorter canonical path is not re-entered via a longer path.
- **Logical work formula** for a valid DAG with `V` tasks, `E_decl` declared edges,
  and `E_uniq` unique resolved edges:
  `work_used = 3 * V + E_decl + 2 * E_uniq`
  (`V + E_decl` validation, `V` DFS pushes, `E_uniq` DFS edge checks, `E_uniq`
  bottom-up merges, `V` output emissions).
- **Uncharged structural costs:** `BTreeMap` lookups and `Vec::sort_unstable` /
  `dedup` comparisons are not charged individually against `max_work_steps`; they are
  bounded structurally by `max_tasks` and `max_edges`.
- **Witness & copy bounds:** Each `NonPureReason` clones at most three `TaskId`s
  (bounded by `max_name_bytes` each); `CycleDetected { path }` contains at most
  `max_traversal_depth + 1` `TaskId`s (bounded by
  `(max_traversal_depth + 1) * max_name_bytes` UTF-8 bytes).
- **Logical output bytes vs. heap memory:** `output_bytes` is a deterministic logical
  accounting metric (`FIXED_SUMMARY_BYTES` + identifier byte lengths), **not** an
  exact measurement of Rust heap allocations or allocator overhead.

## Complexity

Let `V` be the number of tasks, `E_decl` the number of declared edges, `E_uniq`
the number of unique resolved edges, `N` the maximum identifier byte length
(`max_name_bytes`), and `D` the active DFS depth (`max_traversal_depth`):

- **Time:** `O((V + E_decl) log V + E_decl log E_decl)` for canonical indexing,
  sorting, and deduplication, plus **`O(V + E_uniq)`** for iterative DFS and
  bottom-up effect propagation (linear even on deep stacked diamonds). Identifier
  copying and witness cloning add at most `O(V * N)` across emitted summaries and
  `O(D * N)` when constructing a cycle witness.
- **Space:** `O(V + E_decl)` peak transient space during adjacency construction
  (before per-task deduplication), `O(V + E_uniq)` retained graph/stack/summary
  space, and bounded identifier/witness copies (`O(total_name_bytes)` input,
  `O(V * N)` output, `O(D * N)` cycle witness).

## Failure semantics

- All counters use checked arithmetic (`checked_add`); overflows produce typed errors.
- Any validation, cycle, or resource-limit failure returns `Err(AnalysisError)` with
  no partial summaries and leaves the input slice unchanged.
- `AnalysisError::is_uncatchable()` returns `true` for host resource limits and
  `false` for structural/input errors (`EmptyIdentifier`, `DuplicateTask`,
  `CycleDetected`).
- Standard Rust collections (`Vec`, `BTreeMap`, `String`) are used; this prototype
  does not claim recoverable out-of-memory handling.

## Reuse and duplication rationale

Existing call-graph traversal logic in `src/checker.rs` and `src/engine/parser.rs` is
private to those modules, and related prototypes (`pure_task_memo_prototype`,
`task_perf_report_prototype`, `reachability_diag_prototype`) are isolated harnesses
not exported from `src/lib.rs`. Reimplementing a small iterative DFS directly with
`std` avoids touching internal crate visibility or coupling unrelated proposals.

## Remaining limitations

- Does not parse ViLok source files or inspect real AST/IR bodies.
- Trusts caller-supplied local effect metadata.
- Rejects cycles rather than offering conservative cyclic summarization.
- Stores only the first reason witness per task, not the full set of origins.
- Does not model conditional reachability or path-sensitive effects.
- Does not enable task memoization, runtime caching, or new permissions.
