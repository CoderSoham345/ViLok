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

## Open questions for Sajid

1. **Last boundary:** should the last bin include it, as here? The other choice is to count it in `above`. Then every bin follows one rule, and histograms of touching ranges (0 to 10, then 10 to 20) never count a shared boundary twice.
2. **Outside values:** are `below` and `above` right, or should a value outside the boundaries be an error?
3. **Name and result shape:** a library call could be `library stats.histogram using scores, boundaries`. This name is only a suggestion and is not in the catalog. A source version also needs a way to return `below`, the bins and `above` together.
4. **Two histograms:** should the language offer explicit boundaries, equal-width bins, or both? If both, they need different names.

## Files and checks

- `src/histogram_prototype.rs`
- `tests/histogram_prototype.rs`

```sh
cargo test --locked --test histogram_prototype
```
