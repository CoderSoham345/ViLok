# Exact Moving-Window Aggregates for Numeric Lists

> **Proposal only.** New syntax and standard-library names remain unapproved until recorded in [`decisions.md`](../decisions.md).

## Goal

Provide bounded, exact sliding sums, moving averages, and cumulative sums over `Decimal` lists (`src/decimal.rs`) with explicit window length and explicit rounding rules, without introducing floating-point drift or new dependencies.

## Semantics & Error Distinctions

1. **Empty data (`EmptyInput`)**: An empty input list `&[]` is rejected rather than silently returning an empty list, so callers distinguish missing series from valid windows.
2. **Invalid window length (`InvalidWindowLength`)**: `window == 0` is rejected immediately.
3. **Incomplete windows (`WindowExceedsInput`)**: When `window > values.len()`, the call is rejected rather than silently padding or truncating, keeping window boundaries explicit.
4. **Bounded capacity (`TooManyValues`)**: Inputs exceeding `MAX_WINDOW_VALUES` (`10_000`) are rejected to preserve bounded memory and runtime.
5. **Cumulative work (`cumulative_sums`)**: Running totals over `1..=n` are kept separate from fixed-length `sliding_sums` so callers never confuse prefix sums with fixed-width windows.
6. **Rounding rules (`MovingAverageRounding`)**: `moving_averages(values, window, places, rounding)` divides each exact window sum by `Decimal::parse(&window.to_string())` and applies explicit rounding (`HalfUp` via `round_to(places)` or `Truncate` / `Floor` / `Ceiling` as specified).

## Candidate Surface (Unapproved)

- `sliding sums of <list> over <window>`
- `moving averages of <list> over <window> rounded to <places> places`
- `cumulative sums of <list>`

## Hand-Computed Fixtures

- `values = [10, 20, 30, 40]`, `window = 2`:
  - `sliding_sums`: `[30, 50, 70]`
  - `moving_averages(..., places = 2)`: `[15, 25, 35]`
  - `cumulative_sums`: `[10, 30, 60, 100]`
- `values = [1.25, 2.50, 3.75]`, `window = 2`, `places = 2`:
  - `sliding_sums`: `[3.75, 6.25]`
  - `moving_averages`: `3.75 / 2 = 1.875 -> 1.88`, `6.25 / 2 = 3.125 -> 3.13`
