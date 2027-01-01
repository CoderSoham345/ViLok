# Library catalog 1.2.0 (approved)

Status: approved by Sajid in [PR #355](https://github.com/sazid63/ViLok/pull/355)
and recorded in [decisions.md](../decisions.md#library-catalog-120-thirteen-additional-new-meaning-calls).
The thirteen functions are implemented in the shared Rust interpreter and on
in every build with the pure library enabled (`--no-default-features` still
opts out). The sixteen older aliases remain unapproved and opt-in behind
`candidate-library-extended`.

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
| stats.standard_deviation | numbers, places | number | Population standard deviation, rounded once to `places` (a whole number from 0 through 10). |
| stats.sample_standard_deviation | numbers, places | number | Sample standard deviation (divides by n - 1), rounded the same way. Needs at least two numbers. |
| stats.weighted_mean | values, weights | number | `sum(value × weight) / sum(weight)`. One weight per value, no negative weights, at least one weight above 0. |
| stats.cumulative_sums | numbers | list of numbers | Running totals: `10, 20, 30` gives `10, 30, 60`. |
| stats.sliding_sums | numbers, window | list of numbers | Sum of each run of `window` neighbours: `10, 20, 30, 40` over 2 gives `30, 50, 70`. |
| stats.moving_averages | numbers, window | list of numbers | Each sliding sum divided by `window`, rounded like `/`. The sum is kept exact, so an average can be shown even when its sum is too large for a Number. |

An empty list, a window that is not a whole number from 1 through the list
length, a places count outside 0 to 10, mismatched lengths and bad weights
are data errors that `try` can catch. Step and list limits always stop the
run. Standard deviations take the square root of the exact variance ratio,
never of a rounded variance, and round once at the end. So
`0, 0.000002` gives `0.000001` at 10 places, and `0, 8000000000` gives
`4000000000` even though its variance is too large for a Number. Weighted
means and running and windowed totals also keep exact intermediates; only
each value they give back must fit the Number range. The moving-window rules follow the
[moving-window design](moving-window-aggregates.md); window results are new
lists that obey the ordinary list limits.

## Math

| Function | Inputs | Result | What it does |
| --- | --- | --- | --- |
| math.percent_change | old, new | number | `(new - old) × 100 / old` with exact intermediates and one final rounding like `/`, so `100000000000000000` to `200000000000000000` gives `100`. A start of 0 is a data error. With a negative start the sign follows the same formula: `-50` to `-25` gives `-50`. |

## What is left out on purpose

Whole-number helpers such as sign, parity, gcd and lcm belong to #225; clamp
to #194; histograms to #197; dates and durations to #215 and #217; bytes and
encodings to #222; formatting to #223; and collection algorithms to #226.
Character classes (letters, digits) wait on the token classification design
from #272. None of these is in 1.2.0.
