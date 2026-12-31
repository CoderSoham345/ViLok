# Library catalog 1.2.0 (proposed)

Status: implemented in the shared Rust interpreter and on in every build with
the pure library enabled (`--no-default-features` still opts out). Waiting on
Sajid: merging the pull request that adds this file is the go-ahead. Until he
records a decision in [decisions.md](../decisions.md), the feature inventory
lists these calls under "Implemented but not approved".

Catalog 1.2.0 adds thirteen calls. Each one says something the core wording
and catalog 1.1.0 cannot say, so none of them is an alias. They use the
approved call form (`set x to library name using inputs` or
`show library name using inputs`), the same checked input kinds, the shared
step and list budgets, and no host access. Run the example:

```sh
cargo run --locked -- run docs/design/library-catalog-1-2.vilok
```

## Text

Positions count Unicode characters from 1, matching is exact (no case
folding or normalization), and every result is size-checked before it is
allocated.

| Function | Inputs | Result | What it does |
| --- | --- | --- | --- |
| text.trim_start | text | text | Removes Unicode white space from the start only. `trimmed` removes both ends. |
| text.trim_end | text | text | Removes Unicode white space from the end only. |
| text.remove_prefix | text, prefix | text | Removes one exact copy of the prefix if the text starts with it; otherwise gives back the text unchanged. An empty prefix changes nothing. |
| text.remove_suffix | text, suffix | text | The same at the end. |
| text.find_last | text, search | number | Position of the last match, or `0` when there is none. Empty search text is a data error `try` can catch. Overlapping matches count: the last `aa` in `aaa` starts at 2. |
| text.is_number | text | boolean | `yes` when the text, ignoring spaces around it, is a number that `number from` and `ask for a number` would accept; otherwise `no`. It never fails, so a program can check a typed answer before converting it. |

## Statistics

Inputs are lists of numbers. Totals use exact wide intermediates, so only
each final value has to fit the Number range. Divisions round like `/`:
10 decimal places, ties away from zero.

| Function | Inputs | Result | What it does |
| --- | --- | --- | --- |
| stats.standard_deviation | numbers, places | number | Square root of `stats.variance`, rounded to `places` (a whole number from 0 through 10). |
| stats.sample_standard_deviation | numbers, places | number | Square root of `stats.sample_variance`. Needs at least two numbers. |
| stats.weighted_mean | values, weights | number | `sum(value × weight) / sum(weight)`. One weight per value, no negative weights, at least one weight above 0. |
| stats.cumulative_sums | numbers | list of numbers | Running totals: `10, 20, 30` gives `10, 30, 60`. |
| stats.sliding_sums | numbers, window | list of numbers | Sum of each run of `window` neighbours: `10, 20, 30, 40` over 2 gives `30, 50, 70`. |
| stats.moving_averages | numbers, window | list of numbers | Each sliding sum divided by `window`, rounded like `/`. |

An empty list, a window that is not a whole number from 1 through the list
length, a places count outside 0 to 10, mismatched lengths and bad weights
are data errors that `try` can catch. Step and list limits always stop the
run. Standard deviations take the square root of the variance as
`stats.variance` returns it (already rounded to 10 places), then round once
to the requested places. The moving-window rules follow the
[moving-window design](moving-window-aggregates.md); window results are new
lists that obey the ordinary list limits.

## Math

| Function | Inputs | Result | What it does |
| --- | --- | --- | --- |
| math.percent_change | old, new | number | `(new - old) × 100 / old`, rounded like `/`. A start of 0 is a data error. With a negative start the sign follows the same formula. |

## What is left out on purpose

Whole-number helpers such as sign, parity, gcd and lcm belong to #225; clamp
to #194; histograms to #197; dates and durations to #215 and #217; bytes and
encodings to #222; formatting to #223; and collection algorithms to #226.
Character classes (letters, digits) wait on the token classification design
from #272. None of these is in 1.2.0.
