# Collections & Ranges Surface Prototype (Proposal)

> **Status:** Proposal-only design doc and isolated safe-Rust prototype (Part of #214, Part of #226). Keep #226 open until source-level integration is complete.

## Reuse Strategy

- Reuses `src/range_prototype.rs` (`BoundedRange`, `BoundKind`, `RangeLimits`, `RangeError`, `RangeErrorKind`).
- Reuses `src/list_pair_prototype.rs` (`TypedList`, `PairList`, `PairLimits`, `PairError`, `PairErrorKind`, `ValueKind`, `zip_lists`, `enumerate_list`).

## Cumulative Budget Accounting

- `SharedBudget` tracks cumulative `used_items` and `used_steps` across repeated calls; exhausting either limit returns an uncatchable error without mutating counters.
- Constant-space range descriptors (`BoundedRange`) compute `len()` and `is_empty()` without materializing elements.

## Prototype Location

- `src/collections_ranges_surface_prototype.rs` — thin wrapper re-exporting existing range and list-pair prototypes with cumulative `SharedBudget` helpers.
- `tests/collections_ranges_surface_prototype.rs` — deterministic Cargo integration tests.
