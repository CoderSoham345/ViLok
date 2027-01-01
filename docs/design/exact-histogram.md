# Exact numeric histogram (#197)

**Proposal only.** This adds an isolated Rust prototype and tests. The parser, interpreter and library catalog are unchanged. There is no new syntax, permission or dependency.

A histogram counts how many numbers fall into each range. The ranges are called bins, and the numbers that separate them are boundaries. Here the caller lists every boundary, so the bins can have any widths.

## Rules

Example: the boundaries `50, 70, 90, 100` make three bins.

| Value | Counted in |
| --- | --- |
| below 50 | `below` |
| 50 up to, but not including, 70 | bin 1 |
| 70 up to, but not including, 90 | bin 2 |
| 90 up to and including 100 | bin 3 |
| above 100 | `above` |

With the values `72, 85, 90, 85, 61, 100, 45, 104`, the result is `below` 1, bins `1, 3, 2` and `above` 1. That adds up to 8, the number of values.

| Question | Rule | Reason |
| --- | --- | --- |
| Where does a value on a boundary go? | Into the bin that starts there. | Each value has one home, and the [statistics surface](../statistics-surface.md) already uses this rule. |
| What about the last boundary? | The last bin includes it. | No bin starts there. This also matches the statistics surface, and a top score of 100 stays in the top bin. |
| What about values outside the boundaries? | They are counted in `below` or `above`. | Dropping them would hide data. `below`, the bins and `above` always add up to the number of values. |
| What if there are no values? | A valid result with every count 0. | The boundaries are known, so the bins exist. |
| What is an invalid bin definition? | Fewer than two boundaries, a repeated boundary, or a boundary smaller than the one before it. | The error names the first bad boundary, counting from 1. Boundaries are not sorted automatically, because wrong order is often a typing mistake. |
| Are `1` and `1.0` different? | No. As values they count together. As two boundaries they are a repeat. | `Decimal` stores both as the same number. |

A bad definition is an error even when there are no values. That keeps "no data" and "bad bins" apart.

Values are only compared, never added, divided or rounded, so counts are exact. For example, `0.1 + 0.2` lands exactly on a boundary of `0.3`. Input order does not matter, and neither input is changed.

## Limits

The prototype takes [`Decimal`](exact-decimals.md) slices and reuses the existing host limits as its defaults:

| Limit | Default | Source |
| --- | --- | --- |
| Values | 10,000 | `DEFAULT_MAX_LIST_ELEMENTS` |
| Boundaries | 10,000 | `DEFAULT_MAX_LIST_ELEMENTS` |
| Steps in one call | 1,000,000 | `DEFAULT_MAX_RUN_ITERATIONS` |

Each limit is inclusive and checked before any counting. The step cost depends only on the two list lengths. Two full lists need 170,000 steps.

Going over a limit is uncatchable, so `try` could not hide it. A bad bin definition is an ordinary error that `try` could handle.

## Beside the statistics surface

The [statistics surface](../statistics-surface.md) prototype has a histogram too. It is unchanged, and the two answer different questions:

| | Statistics surface | This proposal |
| --- | --- | --- |
| Caller gives | a number of bins | every boundary |
| Bins | equal width, from the smallest value to the largest | any widths |
| Numbers | whole (`i128`) | exact decimals |
| Values outside the bins | cannot happen | counted in `below` and `above` |
| No values | an error, because there is no smallest or largest value | all zeros |

When both are given the same bins, a test checks that they return the same counts.

## Design questions for Sajid

Everything in this section is a **proposal for discussion**, not approved language behavior.
The prototype keeps its current semantics until Sajid records a decision. Examples below use
the prototype's exact-number rules.

### 1. Final bin boundary

The prototype currently makes every bin lower-inclusive and upper-exclusive except the final
bin, which also includes the last boundary. With boundaries `0, 10, 20` and values
`-1, 0, 9, 10, 19, 20, 21`:

| Value | Current prototype | If every bin is half-open |
| --- | --- | --- |
| -1 | `below` | `below` |
| 0 | bin 1 | bin 1 |
| 9 | bin 1 | bin 1 |
| 10 | bin 2 | bin 2 |
| 19 | bin 2 | bin 2 |
| 20 | bin 2 | `above` |
| 21 | `above` | `above` |

| Option | `below` | bin 1 | bin 2 | `above` | Total |
| --- | ---: | ---: | ---: | ---: | ---: |
| A. Current prototype: last bin includes 20 | 1 | 2 | 3 | 1 | 7 |
| B. Every bin half-open; last boundary goes to `above` | 1 | 2 | 2 | 2 | 7 |

The hand-worked example above shows the same difference: with boundaries `50, 70, 90, 100`,
the value `100` makes the current result `below` 1, bins `1, 3, 2`, `above` 1. Option B would
give `below` 1, bins `1, 3, 1`, `above` 2. Both still add up to 8.

- **Consistency with the statistics surface:** #253's histogram also includes the largest
  value in the final bin. Option A lets both proposals share one boundary rule and lets the
  agreement test include data on the final boundary. Option B would make the two histograms
  disagree whenever a value equals the final explicit boundary unless #253 changed too.
- **Touching ranges:** for one-bin histograms with boundaries `0, 10` and `10, 20`, the value
  `10` is counted in both under Option A: the first sees it as its last boundary and the second
  as its first boundary. Under Option B the first puts `10` in `above` and the second puts it
  in its first bin, so a partition built from touching ranges counts the shared boundary once.
- **Count preservation:** both options keep `below + sum(bins) + above` equal to the number of
  values. Option B changes the meaning of `above` from "larger than the last boundary" to
  "equal to or larger than the last boundary", so the field comment and the design page would
  need updating.
- **Predictability:** Option A keeps the largest input in the top bin, which is convenient for
  a maximum score of `100`. It has one exception to the lower-inclusive rule. Option B has a
  single rule for every bin, but a caller who thinks of `100` as the top edge must add a
  boundary above `100` to keep it in a bin.
- **Boundary duplication:** Option A can count a shared edge twice when several histograms are
  built from touching ranges. Option B avoids that duplication at the cost of an `above`
  bucket for the last edge itself.
- **Compatibility with existing tests:** the current tests intentionally place values on the
  first, interior and final boundaries (`0, 10, 20, 30` and the `100` example), and the
  agreement test includes values on the final equal-width boundary. Option B requires changing
  those expectations and the `value == last` branch in `src/histogram_prototype.rs`. No source
  syntax has shipped yet, so this is a proposal compatibility choice rather than a released
  behavior break.
- **Reasoned recommendation for discussion:** keep Option A while the explicit and equal-width
  proposals are presented together, because #253 already uses it and the shared rule keeps
  their agreement test meaningful. If Sajid wants touching ranges to be a first-class use case,
  settle Option B before source syntax is approved and record the resulting convention change
  for both proposals. The maintainer makes the final choice.

### 2. Outside values

The prototype counts values below the first boundary in `below` and values above the last
boundary in `above`. For values `-5, 0, 3, 9, 10, 11, 99` with boundaries `0, 5, 10`, the
current result is `below` 1, bins `2, 2`, `above` 2, total 7. The alternative would reject the
input when any value is outside the boundaries.

- **Exact count preservation:** the current result keeps every value, including outliers, and
  preserves the total-count invariant. Rejection returns no histogram for the dataset, so the
  caller must handle an error before seeing any counts. Partially returning bins and hiding
  dropped values would break the invariant and is not recommended.
- **Empty input:** with valid boundaries, an empty value list remains a valid all-zero result
  in either design. Invalid boundaries remain an error even with no values. Rejection only
  changes non-empty datasets containing an out-of-range value.
- **User expectations:** `below` and `above` are useful for scores, measurements and sensor
  readings where outliers are real data. Strict rejection helps when every value is expected
  to fall inside a known window and a mistake should be visible, but it makes callers write
  extra range checks for ordinary outliers.
- **Error reporting:** rejecting outside values needs a new catchable data error with plain
  wording. Input order must not make the result unstable, so the error would need a defined
  report such as the smallest or first out-of-range value; the current boundary errors name
  the first bad boundary position. A new error would also need tests for values below,
  above, on both sides, and all-outside datasets, plus a rule for whether the boundary check
  or the value check is reported first.
- **Compatibility with existing proposals:** the prototype's result shape, documentation and
  several tests (`outside_values_are_counted_and_never_dropped`,
  `matches_a_plain_scan_of_every_bin`, bounded enumeration, and fractional boundary tests)
  deliberately assert `below`/`above` counts. The equal-width #253 histogram cannot have
  outside values because its bins span the smallest and largest values, so this is specific
  to explicit boundaries.
- **Reasoned recommendation for discussion:** keep `below` and `above` as the default because
  they preserve all counts and communicate outliers explicitly. If strict containment is
  needed later, it can be a separate named call or an explicit option rather than changing the
  basic histogram. This remains a maintainer decision.

### 3. Public name and result shape

A possible source expression is:

```vilok
library stats.histogram using scores, boundaries
```

This is **only a suggestion** and is not in catalog 1.2.0. Existing library calls use the
approved `library name using inputs` form, take existing typed names or scalar literals, return
one value kind, and are checked against a closed allowlist. There is no multi-value return,
no dynamic registration and no record-result library call today.

Possible result shapes:

| Option | Example for the worked result | Trade-offs |
| --- | --- | --- |
| Flat list of numbers | `1, 1, 3, 2, 1` (layout `below`, bins in order, `above`) | Uses the existing `list of numbers` result kind and needs no engine type. Positional indexing is easy to misread, and the caller must remember that there are `boundaries - 1` middle entries. |
| New dedicated histogram value | Named parts `below`, `counts`, `above` | Clear and close to the Rust prototype. Needs new kind, display, JSON, type-inspection and error rules, so it is a much larger language decision. |
| Fixed record with fields | `below`, `counts`, `above` | Current fixed-record fields hold scalar text/number/boolean values, not a list, so a `counts` list field would require extending the record model. |
| Separate calls | e.g. one call for counts and others for `below`/`above` | Uses existing result kinds, but repeats validation and counting, or needs a shared handle, and can disagree if called at different times. Not recommended as the main design. |

The Rust prototype's `Histogram { below, counts, above }` is the conceptual shape regardless of
which source representation is chosen. The flat list is the smallest compatible representation
if source syntax is approved; a dedicated value is clearer if the language is willing to add a
new result kind. The maintainer needs to decide the name, whether the result carries its
boundaries, and which representation (if any) enters the catalog. No parser, engine or catalog
change is made here.

### 4. Two histogram designs

The statistics surface (#253) and this proposal answer different questions:

| | Explicit-boundary prototype (#197) | Statistics surface (#253) |
| --- | --- | --- |
| Caller gives | every boundary | number of equal-width bins |
| Bin edges | any strictly increasing exact decimals | equal widths from smallest to largest value |
| Number kind | bounded exact `Decimal` | whole `i128` prototype |
| Values outside | counted in `below` and `above` | impossible because bins span the data |
| No values | valid all-zero result | error (`cannot build histogram of empty data`) |
| Boundary convention | lower-inclusive, final bin inclusive | lower-inclusive, final bin inclusive |
| Result | `below`, counts, `above` | `min`, `max`, counts |

- **Can they coexist?** Yes if they have distinct names and documentation. The explicit form
  can represent unequal widths, exact decimal boundaries and outliers; the equal-width form is
  simpler when a bin count is enough. Neither replaces the other, and the statistics surface
  must stay unchanged as requested by #197.
- **Naming options:** keep the descriptive term `histogram` for one and use a distinct
  snake_case name for the other, for example `stats.histogram` for equal-width bins and
  `stats.binned_histogram` or `stats.boundary_histogram` for explicit boundaries, or the
  reverse (`stats.histogram` plus `stats.equal_width_histogram`). None of these names is in
  the approved catalog; `library-catalog-1-2.md` explicitly leaves histograms to #197.
- **Duplicated semantics or compatibility issues:** both share the single boundary convention
  chosen in question 1, but their input kinds, empty-data behavior, result fields and range
  semantics differ. Reusing one result shape for both would lose either `min`/`max` or
  `below`/`above`, and changing #253 is out of scope. Calling both `stats.histogram` would
  make the intended meaning depend on argument kinds, which the closed signature table does
  not express cleanly.
- **Reasoned recommendation for discussion:** leave #253 unchanged and keep this prototype
  isolated until the maintainer decides whether both source calls are wanted. If both are
  approved later, give them distinct names with the differences in this table stated in the
  catalog reference. If only one is wanted, that is a product decision for Sajid; the explicit
  form is more general, while the equal-width form is simpler.

## Limitations and remaining maintainer decisions

- The prototype is isolated Rust: no parser, interpreter, catalog, permission or grammar
  changes, and no new dependency. Passing its tests does not make any syntax available.
- It uses ViLok's existing exact `Decimal` comparison and never converts to floating point.
  Its numeric range and scale follow the current decimal module, whose storage choices remain
  open elsewhere.
- Limits are inclusive host limits using the existing list and run defaults; exceeding a limit
  is uncatchable, while bad bin definitions are ordinary catchable errors. Boundary order is
  not sorted automatically, and errors name the first bad boundary position.
- Open for Sajid: the final-boundary convention (question 1), outside-value policy (question 2),
  the source name and result shape (question 3), and whether equal-width and explicit-boundary
  histograms both appear (question 4).

## Files and checks

- `src/histogram_prototype.rs`
- `tests/histogram_prototype.rs`

The tests cover boundary values, outside values, empty input, invalid and out-of-order
boundaries, repeated values, fractions up to 18 decimal places, spelling equivalence, exact
count conservation including a bounded enumeration over reordered datasets, maximum sizes,
limits, overflow safety, plain-rule agreement, and agreement with the #253 histogram.

```sh
cargo test --locked --test histogram_prototype
```
