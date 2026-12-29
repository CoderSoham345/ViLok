# Qualified Pure Statistics Library Surface (Proposal)

> **Status:** Proposal-only design document and synthetic in-memory prototype (Part of #214, building on #147, #197, and #232). Keep #224 open until the qualified source surface is integrated.

## Supported Qualified Surface

- **Core summaries:** `count`, `sum`, `mean`, `min`, `max`, `median`
- **Dispersion:** `variance_population` (divides by `n`) and `variance_sample` (divides by `n - 1`)
- **Quantiles:** Nearest-rank convention (`rank = ceil(p * n)`, 1-indexed) for deterministic, exact element selection.
- **Histograms:** Fixed bin count `k`, half-open intervals `[low, high)` with the final bin inclusive `[low, high]`.

## Rounding, Precision & Exact Intermediate Variance

- **Result precision:** `mean_x100`, `median_x100`, `variance_population_x100`, and `variance_sample_x100` return results scaled by `100` (2 decimal places), rounded **once** at the final step with **ties away from zero** (matching `src/decimal.rs::round_to`).
- **No premature mean rounding:** Variance uses the exact unrounded integer identity `(n * sum(x^2) - (sum(x))^2) / (n^2)` (population) or `/ (n * (n - 1))` (sample) in checked `i128` arithmetic before rounding once.

## Empty Data, Small Samples & Work Budget

- `count([]) = 0`, `sum([]) = 0`; `mean`, `min_max`, `median`, `variance_population`, `quantile`, and `histogram` reject empty input.
- `variance_sample` rejects `n < 2` explicitly.
- `max_steps` accounts for **all passes** including sorting (charged `n * ceil(log2(n))` steps), summation, min/max, variance, and histogram bucketing.
- Overflow or limit exhaustion fails atomically and is marked uncatchable so `try` cannot swallow resource termination.

## Known Hand-Worked Examples

- `[2, 4, 4, 4, 5, 5, 7, 9]`: `count = 8`, `sum = 40`, `mean = 5.00`, `min = 2`, `max = 9`, `median = 4.50`, `variance_population = 4.00`, `variance_sample = 4.57`.
- `[1, 2, 2]` (non-integral): `mean = 1.67`, `variance_population = 0.22`, `variance_sample = 0.33`.

## Prototype Location

- `src/statistics_surface_prototype.rs` — isolated, dependency-free, `#![forbid(unsafe_code)]` prototype.
- `tests/statistics_surface_prototype.rs` — deterministic Cargo integration tests.
