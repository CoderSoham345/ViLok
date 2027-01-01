# Exact Quantiles and Interquartile Range (Proposal)

> **Status:** Proposal-only candidate for issue #386. It extends the
> isolated Rust prototype in `src/stats_prototype.rs` (with its harness
> in `tests/stats_prototype.rs`). It does not approve public syntax,
> change default behaviour, or add dependencies or host permissions.
> The approved nearest-rank `percentile` behaviour is unchanged.

## Chosen rule

Linear interpolation between closest ranks (the "type 7" convention,
as in R's default and Excel's inclusive percentile). For a whole
percentile `p` in `0..=100` and `n` sorted values, the zero-based rank
is `h = (n - 1) * p / 100`. Writing `lo = floor(h)` and
`r = (n - 1) * p mod 100`, the quantile is
`x[lo] + (r / 100) * (x[lo + 1] - x[lo])`. The endpoints are exact
sample elements: `p = 0` is the minimum and `p = 100` is the maximum.
At `p = 50` the result agrees with the existing `median`.

This is deliberately different from the approved `percentile`, which
uses nearest-rank selection and always returns a sample element. The
interpolated candidate is smoother for quartiles and IQR, at the cost
of returning values that may not appear in the sample. Which rule (if
either) becomes public syntax is a maintainer decision.

## Precision and exactness

- Input precision: the percentile is a whole percent (`u32`,
  `0..=100`), matching the existing `percentile` prototype. Finer
  percentile steps would need a wider input type and are out of scope
  for this candidate.
- Output precision: exact, with no rounding. Aligning the two
  neighbouring values to a common scale `s` makes the interpolated
  result an integer count of `10^-(s + 2)`, so it is returned as a
  normalized exact `Decimal` with scale at most `s + 2`. For example
  the 25th percentile of `[1.5, 2.25]` is exactly `1.6875`.
- Intermediates are checked `i128` operations. Overflow (for example
  interpolating halfway to `i128::MAX`) fails atomically as an
  uncatchable arithmetic error instead of wrapping. No binary
  floating point is used anywhere.

## Bounds and edge cases

- The sample is copied and sorted under the existing `StatsLimits`
  item and step budgets; the caller's order is preserved, and
  `quartiles` sorts once for all three quartiles plus the IQR.
- Empty input is rejected. A singleton sample returns that value for
  every percentile, with an IQR of zero.
- Duplicates need no special case: equal neighbours interpolate to
  themselves.
- `quartiles` returns the first quartile, median, third quartile and
  `third - first`; `interquartile_range` returns just the last of
  these.

## Hand-worked examples

- `[1, 2, 3, 4]`: q1 = 1.75, median = 2.5, q3 = 3.25, IQR = 1.5.
- `[10, 20, 30, 40, 50]`: percentiles 0/25/50/75/100 are
  10/20/30/40/50, IQR = 20.
- `[2, 2, 2, 5]`: q1 = 2, median = 2, q3 = 2.75, IQR = 0.75.
- `[-4, -1, 2]`: q1 = -2.5, median = -1, q3 = 0.5, IQR = 3.
