# Bounded Exact Polynomial Interpolation (Proposal)

> **Status:** Isolated proposal for issue #462 (`src/polynomial_interpolation_prototype.rs`
> and `tests/polynomial_interpolation_prototype.rs`). Separate from #388 root bracketing.
> No public ViLok syntax, default runtime behavior, dependencies, floating point, or host
> permissions are changed.

## Model and coefficient order

Given `n` distinct rational sample points `(x, y)`, `interpolate` constructs the unique
polynomial of degree at most `n - 1` that passes through every point exactly.

It reuses `Fraction`, `Limits`, and `Error` from `src/rational_fraction_prototype.rs`
directly (loaded via `#[path = "rational_fraction_prototype.rs"]`) so the fraction rules
are not duplicated. No existing prototype files are modified.

Coefficients are stored from the constant term up: `[c_0, c_1, ..., c_d]` represents
`c_0 + c_1*x + ... + c_d*x^d`. After verification passes, trailing zeros are removed,
while always keeping at least one coefficient. The zero polynomial is `[0]` with degree `0`.

## Deterministic behavior

Before any arithmetic runs, `interpolate` copies the input points and sorts them by `x`.
As a result:

- Any permutation of the same sample points produces the exact same coefficients.
- Duplicate `x` detection always reports the smallest duplicate `x`.
- Overflow or magnitude errors during calculation occur in the exact same order regardless
  of input order.

## Worked example

Using the quadratic from the test suite:

- Samples: `(0, 1/4)`, `(1, 5/12)`, `(2, 19/12)`
- Newton divided differences (in place):
  - First order: `(5/12 - 1/4) / (1 - 0) = 1/6`, `(19/12 - 5/12) / (2 - 1) = 7/6`
  - Second order: `(7/6 - 1/6) / (2 - 0) = 1/2`
  - Table result: `[1/4, 1/6, 1/2]`
- Expand to monomial coefficients (constant term first):
  - `1/4 + (1/6)x + (1/2)x(x - 1) = 1/4 - (1/3)x + (1/2)x^2`
  - Coefficients: `[1/4, -1/3, 1/2]`, degree `2`
- Exact evaluation:
  - At `x = 3`: `1/4 - 1 + 9/2 = 15/4`
  - At `x = -1/2`: `1/4 + 1/6 + 1/8 = 13/24`

## Complexity and limits

- **Time:** `O(n^2)` for `interpolate` and `O(d)` for `evaluate`.
- **Memory:** `O(n)`. Both Newton divided differences and expansion to normal coefficients
  are done in place inside a single coefficient vector alongside the sorted copy of points.
  `n` is at most `64`.
- **Point cap:** `limits.max_points` is clamped to the fixed hard cap `MAX_POINTS = 64` that
  callers cannot raise.
- **Work limit:** `limits.max_work` bounds the exact count of `Fraction` `add`, `sub`, `mul`,
  and `div` operations.
- **Fraction limits:** `limits.fraction.magnitude` bounds every numerator and denominator
  (both inputs and intermediates); `limits.fraction.places` is passed through untouched.

## Work formula

Each `Fraction` `add`, `sub`, `mul`, or `div` counts as 1 work unit. Operations are never
skipped when a runtime value happens to be zero, so the cost depends only on `n` (or `d`).
Sorting comparisons are not counted.

For `interpolate` on `n` points:

- Divided differences: `3n(n - 1) / 2` (`sub`, `sub`, `div` per step)
- Expansion to monomial coefficients: `n(n - 1)` (`mul`, `sub` per step; only existing
  terms are updated)
- Exact verification before trimming zeros: `2n(n - 1)` (`mul`, `add` per Horner step)
- **Total:** `9n(n - 1) / 2` (for example: `0` for `n = 1`, `9` for `n = 2`, `27` for `n = 3`,
  `54` for `n = 4`, `18,144` for `n = 64`)

For `evaluate` on a polynomial of degree `d`: **`2d`** (`mul`, `add` per Horner step).

The full cost is computed with checked arithmetic and rejected before any `Fraction`
arithmetic runs.

## Order of checks and errors

`interpolate` checks in this exact order and never returns a partial result or panics on
caller input:

1. Empty input (`Error::EmptyPoints`)
2. Point count above `min(limits.max_points, 64)` (`Error::TooManyPoints`)
3. Work needed above `limits.max_work` (`Error::WorkLimit`)
4. Every input `x` and `y` rebuilt via `Fraction::new` against `limits.fraction`
   (`Error::Arithmetic(FractionError::Limit)` or `Range` / `ZeroDenominator`), ensuring
   single-point inputs are checked even when zero arithmetic runs
5. Sort copy by `x` and reject any adjacent duplicate `x`, even when `y` matches
   (`Error::DuplicateX`, reporting the smallest duplicate)
6. Exact divided differences, expansion, and verification (`Error::Arithmetic(...)` or
   `Error::VerificationFailed`)

`evaluate` checks work (`2d`), rebuilds `x` and every stored coefficient via
`Fraction::new` against `limits.fraction`, and then evaluates with Horner's method.

| Error | Plain-English meaning |
| --- | --- |
| `EmptyPoints` | No sample points were supplied. |
| `TooManyPoints` | More than `min(max_points, 64)` sample points were supplied. |
| `DuplicateX` | Two or more sample points share the same `x` coordinate (smallest reported). |
| `WorkLimit` | Needed arithmetic steps exceed `max_work` (reports both counts). |
| `Arithmetic` | `Fraction` failed; `Display` renders a plain-English sentence for each `FractionError` case (`ZeroDenominator`, `Range`, `Limit`, `NumberRange`). |
| `VerificationFailed` | Safety check if a re-evaluated sample disagrees with `y`. Exact arithmetic should make this unreachable; there is no test hook to force it. |

## Limitations

- `Fraction` stores numerators and denominators as `i64`. An intermediate divided difference
  or Horner value can overflow `i64` (or exceed `magnitude`) even when the final polynomial
  coefficients would fit.
- Exact interpolation only: no least-squares fitting, smoothing, or noisy-data handling.
- High-degree polynomials through many points can produce very large rational coefficients
  and steep intermediate growth.

## Relation to existing numerical helpers

- `numerics.interpolate` (opt-in `candidate-numerical-helpers`) performs **linear**
  interpolation or extrapolation between two points `(x0, y0)` and `(x1, y1)`, rounded once
  to 0–10 decimal places. This prototype interpolates a polynomial of degree up to `63`
  through up to `64` distinct points with exact rationals and no rounding.
- `numerics.polynomial` only **evaluates** a supplied list of ViLok `Number` coefficients
  ordered **highest degree first**. This prototype constructs and evaluates exact `Fraction`
  coefficients ordered **constant term first**.
