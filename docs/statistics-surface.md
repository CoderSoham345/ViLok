# Qualified Pure Statistics Library Surface (Proposal)

> **Status:** Proposal-only design document and synthetic in-memory prototype (Part of #214, building on #147, #197, and #232). No public grammar changes or existing language behavior modifications are included.

## Supported Qualified Surface

Reuses exact decimal semantics without duplicating core statistics integration:
- **Core summaries:** `count`, `sum`, `mean`, `min`, `max`, `median`
- **Dispersion:** `variance_population` (divides by `n`) and `variance_sample` (divides by `n - 1`)
- **Quantiles:** Nearest-rank convention (`rank = ceil(p * n)`, 1-indexed) for deterministic, exact element selection without floating-point drift.
- **Histograms:** Fixed bin count `k`, half-open intervals `[low, high)` with the final bin inclusive `[low, high]`.

## Empty Data, Small Samples & Precision

- `count([])` returns `0`; `sum([])` returns `0`.
- `mean`, `min`, `max`, `median`, `variance_population`, `quantile`, and `histogram` reject empty input with readable English diagnostics.
- `variance_sample` rejects `n < 2` explicitly.
- All intermediate sums/products use checked `i128` arithmetic scaled to exact decimal precision; no silent wrapping or external runtime dependencies.

## Host Resource Limits & Atomic Failures

- `max_items`, `max_bins`, `max_steps`
- Overflow or limit exhaustion fails atomically and is marked uncatchable so `try` cannot swallow resource termination.

## Known Hand-Worked Example

For `[2, 4, 4, 4, 5, 5, 7, 9]`:
- `count = 8`, `sum = 40`, `mean = 5`, `min = 2`, `max = 9`, `median = 4.5`, `variance_population = 4`.

## Prototype Location

- `src/statistics_surface_prototype.rs` — isolated, dependency-free, `#![forbid(unsafe_code)]` prototype.
- `tests/statistics_surface_prototype.rs` — deterministic Cargo integration tests.
