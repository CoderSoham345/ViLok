# Merge local schedule intervals (proposal only)

This isolated Rust model addresses issue #200. It does not add ViLok
commands, change approved syntax, or connect to the interpreter, calendar
services, clocks, files or networks. The endpoint convention is a candidate
until the language design is approved.

## Endpoint rules

- Each interval is half-open: `[start, end)` includes its start and excludes
  its end.
- A reversed interval (`start > end`) is invalid and reports its original
  zero-based input index. It is never silently reordered.
- An interval with identical endpoints is empty. It contributes nothing and
  is discarded, including when all intervals are empty.
- Overlapping intervals and duplicates coalesce. Touching intervals also
  coalesce: `[09:00, 10:00)` plus `[10:00, 11:00)` equals
  `[09:00, 11:00)`, with no gap. A genuine positive gap remains separate.
- Output is sorted by ascending start and has no empty, overlapping or
  touching intervals. Re-merging the output produces the same result.

`merge_dates` accepts the existing checked Gregorian
[calendar dates](../calendar-dates.md); `merge_times` accepts the existing
[time-of-day](../time-of-day.md) values on a single day. Date and time
endpoints are not mixed. No new sentinel is invented beyond the supported
year range (0001–9999) or latest time (23:59:59). The excluded end must itself
be representable. A same-day time interval cannot wrap midnight; callers
would need a separate date/time representation with explicit day boundaries.
Explicit offsets are deliberately not accepted: ordering timestamps in
different offsets would need checked normalization and separate design approval.
The [duration prototype](../../src/duration_prototype.rs) can calculate a
date interval's whole-day extent without changing these membership rules.

For example, input dates corresponding to a schedule from January 1 to 3,
January 3 to 5, and January 8 to 9 produce two date intervals: January 1
to 5 (the first two combine) and January 8 to 9, with each end excluded.

## Bounds and failures

The caller may lower the default caps of 4096 input intervals and 118784
work units, but may not raise them. Input count includes empty and duplicate
intervals. For `n` supplied intervals, let `p = ceil(log2(n))` for
`n > 1`, otherwise zero. The conservative charge is `n * (5 + 2 * p)`,
checked before validation, allocation or sorting. Each merge-sort pass
processes at most one comparison and one write per item; the base units
cover input validation, two bounded copies and the compaction scan/writes.
All typed comparisons have fixed-size endpoints. The hard count cap bounds
the arithmetic and each of the two temporary arrays. A host can lower
the work or count cap; the maximum-size input requires the full default
work budget even if every interval is identical.

The algorithm uses a deterministic bottom-up merge sort followed by a
single linear union sweep. Time is O(n log n); temporary storage is O(n).
Allocation failure, count/work limit exhaustion or reversed input returns
an error and leaves the caller's data unchanged, with no partial result.

## Run the proposal

```sh
cargo test --locked --test interval_merge_prototype
```

The harness includes runnable Rust fixtures for exact dates and same-day times,
overlap, adjacency, gaps, empty/reversed intervals, duplicates, leap years,
extreme valid endpoints, all permutations of a four-interval set, and exact
resource boundaries. There is intentionally no runnable ViLok syntax example
because the interpreter does not expose this operation.
