# Unified Pure Surface for Collections & Ranges (Proposal)

> **Status:** Proposal-only design document and synthetic in-memory prototype (Part of #214, building on #152 and #153, coordinating with #196 and #198). No public grammar changes or existing language behavior modifications are included.

## Scope & Reuse

- Exposes a single common pure surface over typed values without creating competing container types.
- **`zip`** — strict equal-length pairing (no silent truncation).
- **`enumerate`** — deterministic one-based `(Int, T)` indexing.
- **`RangeDesc` & `slice_range`** — constant-space descriptor slicing without eagerly copying potentially unbounded ranges.
- **`traverse_range`** — bounded lazy traversal honoring host limits.
- **`stable_partition`** (coordinating with #196) — preserves relative order of matching and non-matching elements.
- **`sorted_binary_search`** (coordinating with #198) — rejects unsorted inputs deterministically before searching.

## Cumulative Allocation & Work Budgets

Tracks host-selected limits atomically across chained/repeated calls:
- `max_items`
- `max_steps`
- `max_alloc_bytes`

Overflow or limit exhaustion fails atomically and is marked uncatchable so `try` cannot swallow resource termination.

## Prototype Location

- `src/collections_ranges_surface_prototype.rs` — isolated, dependency-free, `#![forbid(unsafe_code)]` prototype.
- `tests/collections_ranges_surface_prototype.rs` — deterministic Cargo integration tests.
