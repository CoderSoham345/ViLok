# Pure library extension: catalog 1.1.0

> **Status:** Partly on. Eight calls that add new meaning are part of
> catalog 1.1.0 and work in every build with the pure library enabled:
> `math.truncate`, `math.factorial`, `math.combinations`,
> `math.permutations`, `stats.product`, `stats.variance`,
> `stats.sample_variance` and `text.reverse`. The other sixteen repeat
> wording the core already has (see the table below), so they stay
> candidates: a host opts in with the `candidate-library-extended` Cargo
> feature, and without it those names are unknown at check time, before any
> step runs. [Runnable example of the eight](library-approved-extra.vilok).
> Part of #214.

The extension adds 24 functions in three groups: exact number helpers
(`math`), statistics over number lists (`stats`) and more text helpers
(`text`). They use the approved call form and nothing else. This first
sample uses three opt-in aliases, so it needs `candidate-library-extended`:

```vilok
set side to library math.square_root using 2, 4
set scores to list of 72, 85, 90, 85, 61, 100
set average to library stats.mean using scores
set parts to library text.split using "tea,milk,sugar", ","
```

Try the [runnable example](library-extension-source.vilok). It also uses
opt-in aliases, so build with the feature:

```sh
cargo run --locked --features candidate-library-extended -- check docs/design/library-extension-source.vilok
cargo run --locked --features candidate-library-extended -- run docs/design/library-extension-source.vilok
```

The eight approved calls need no feature and have their own
[example](library-approved-extra.vilok): `cargo run --locked -- run docs/design/library-approved-extra.vilok`.

To approve one of the sixteen aliases, add its name to `APPROVED_EXTRA` in
[the catalog](../../src/engine/library.rs), remove it from the table below,
update the tests and record the decision in [decisions.md](../decisions.md).
Do not add `candidate-library-extended` to the `default` features: that would
switch on all sixteen at once.

## Same rules as catalog 1.0.0

- A closed list of names written in Rust. Programs cannot register, load or
  compute function names. No file, network, shell, clock, randomness or
  secret access.
- Input kinds and the number of inputs are checked before the program runs.
- Every call charges the shared run work ledger, then charges its own scan,
  output and stored list items. Size, storage and work limits stop the run,
  even inside `try`.
- Bad data (an empty list for a mean, reversed bounds, a negative square
  root) is a recoverable error, so `try` ... `otherwise` can handle it.
- Results are exact ViLok values. There is no binary floating point.

## Same meaning as existing wording

Like catalog 1.0.0, which already has `text.length` beside `length of`, some
entries give a qualified library name to something the core can already say.
They return the same result, so a reviewer can keep or drop them as a group.
All sixteen calls in this table are still off in ordinary builds.

| Library call | Existing wording | Status of the wording |
| --- | --- | --- |
| `text.split`, `text.join`, `text.replace` | `split ... at`, `joined by`, `replace every ... with ... in` | approved |
| `stats.sum`, `stats.mean`, `stats.minimum`, `stats.maximum` | `sum of`, `average of`, `minimum of`, `maximum of` | candidate |
| `math.power`, `math.square_root`, `math.ceiling`, `math.floor` | `to the power of`, `square root of`, `round ... up`, `round ... down` | candidate |
| `math.absolute`, `math.minimum`, `math.maximum` | `absolute value of`, `smaller of`, `larger of` | candidate |
| `text.repeat`, `text.count` | `repeated ... times`, `count ... in` | candidate |

The library forms add explicit places for square roots, exact wide
intermediates for statistics and the same call shape as the rest of the
catalog. If Sajid prefers one way to say each thing, these rows are the ones
to remove before approval.

## Left out on purpose

Open issues and pull requests already cover some nearby functions, so this
extension does not add them: clamp and interval checks (#194), histograms
(#197), running and moving-window totals (#271, PR #285), word and
character-class tokenizing (#272), formatting and padding (#223), and
whole-number gcd, lcm, sign, parity and divisibility (#225).

## Math

All inputs and results are ordinary exact Numbers. The input descriptions
name the parameters; they do not introduce new kinds.

| Function | Inputs | Result |
| --- | --- | --- |
| `math.absolute` | number | the value without its sign |
| `math.floor` | number | the nearest whole number at or below it |
| `math.ceiling` | number | the nearest whole number at or above it |
| `math.truncate` | number | the whole part, dropping the fraction toward zero |
| `math.minimum`, `math.maximum` | number, number | the smaller or larger value |
| `math.power` | base, exponent | exact `base` to a whole exponent from 0 to 4096 |
| `math.square_root` | number, places | square root rounded to 0 to 10 places |
| `math.factorial` | whole number 0 to 20 | `n!` |
| `math.combinations` | n, k | ways to choose `k` of `n` items, order ignored |
| `math.permutations` | n, k | ordered ways to pick `k` of `n` items |

- `math.power` refuses a negative or fractional exponent. `0` to the power
  `0` is `1`. A result outside the Number range, or one that needs more than
  18 decimal places (such as `0.1` to the power `19`), fails instead of
  being rounded.
- `math.square_root` needs the number of places because most roots never
  end. It finds the exact root to one extra digit and rounds that digit,
  ties away from zero, like `round ... to ... places`. So the result is the
  correctly rounded root, not a rounded estimate. Negative inputs fail.
- `math.factorial`, `math.combinations` and `math.permutations` need whole
  numbers with `0 <= k <= n`. Every step is checked, so a result above the
  Number range fails instead of wrapping.

Run a small example covering every math function. It includes opt-in aliases
such as `math.absolute`, so it needs `candidate-library-extended`:

```vilok
show library math.absolute using -3
show library math.floor using 1.5
show library math.ceiling using 1.5
show library math.truncate using -1.5
show library math.minimum using 3, 5
show library math.maximum using 3, 5
show library math.power using 2, 3
show library math.square_root using 2, 4
show library math.factorial using 5
show library math.combinations using 5, 2
show library math.permutations using 5, 2
```

Expected: `3`, `1`, `2`, `-1`, `3`, `5`, `8`, `1.4142`,
`120`, `10`, `20`.

## Statistics

Inputs are lists of numbers; all results are ordinary numbers. Median,
percentile, spread and modes already have approved source wording (`median of scores` and so on), so they are not
repeated in the library.

| Function | Inputs | Result |
| --- | --- | --- |
| `stats.sum` | numbers | exact total; `0` for an empty list |
| `stats.product` | numbers | exact product; `1` for an empty list |
| `stats.mean` | numbers | total divided by the count |
| `stats.minimum`, `stats.maximum` | numbers | smallest or largest item |
| `stats.variance` | numbers | population variance |
| `stats.sample_variance` | numbers | sample variance (divides by `n - 1`) |

- `stats.sum`, `stats.mean` and the variances keep every intermediate exact
  and unlimited by the Number range; only the final result has to fit. So
  the mean of `9000000000000000000, 9000000000000000000` works even though
  their total is too large to show, and the variance of `0.3333333333, 1` is
  exact even though its squares need 20 decimal places. The only rounding is
  the one final division in `stats.mean` and the two variances, which
  follows the approved `/` rule: 10 decimal places, ties away from zero. The
  variance is `(n * sum(d^2) - sum(d)^2) / (n * n)`, with each `d` measured
  from the first item.
- `stats.product` multiplies in order with ordinary checked Numbers, so each
  running product must stay in the Number range and within 18 places.
- An empty list is an error for `stats.mean`, `stats.minimum`,
  `stats.maximum` and `stats.variance`. `stats.sample_variance` needs at
  least two numbers.
- For standard deviation, take the square root of the variance:
  `library math.square_root using spread, 4`.

This sample uses one existing numeric list for every statistics call. It
includes opt-in aliases such as `stats.sum`, so it needs
`candidate-library-extended`:

```vilok
set scores to list of 1, 2, 3
show library stats.sum using scores
show library stats.product using scores
show library stats.mean using scores
show library stats.minimum using scores
show library stats.maximum using scores
show library stats.variance using scores
show library stats.sample_variance using scores
```

Expected: `6`, `6`, `2`, `1`, `3`, `0.6666666667`, `1`.

## Text

These add to the approved `text.*` functions and follow the same Unicode
rules: they count Unicode scalar values, not grapheme clusters or bytes, and
never normalize text or change its case.

| Function | Inputs | Result |
| --- | --- | --- |
| `text.reverse` | text | text (reverse scalar order) |
| `text.repeat` | text, number (count) | text (repeated a whole number of times) |
| `text.count` | text, text (search) | number (non-overlapping matches) |
| `text.replace` | text, text (old), text (new) | text (every literal match replaced) |
| `text.split` | text, text (separator) | list of text (keeping empty pieces) |
| `text.join` | list of text, text (separator) | text (separator between items) |

- `text.reverse` reverses Unicode scalar values. A letter written with a
  separate combining mark, such as many Bangla or Hindi vowel signs, can
  come out with the mark on the other side.
- Empty search text and an empty separator are errors, as in `text.find`.
- `text.replace` and `text.repeat` work out the exact size of the result
  before building it. A result above the host's text size limit stops the
  run and nothing is allocated.
- `text.split` returns a text list, which cannot hold control characters,
  so a piece with a tab or other control character fails. Empty pieces are
  kept, so `text.join` with the same separator gives the original text back.

Try the text calls. The sample includes opt-in aliases such as `text.split`,
so it needs `candidate-library-extended`:

```vilok
show library text.reverse using "abc"
show library text.repeat using "ab", 3
show library text.count using "banana", "an"
show library text.replace using "a.b", ".", "-"
set parts to library text.split using "a,,b", ","
show length of parts
show library text.join using parts, "+"
```

Expected: `cba`, `ababab`, `2`, `a-b`, `3`, `a++b`.

The platform and resource rules are shared with
[the approved catalog](pure-library-source.md#shared-limits-and-verification)
for all 24 calls. The normal browser build has the eight approved calls and
not the sixteen opt-in aliases.

## Tests

- Unit tests for every function, including edges, limits and recoverable
  versus fatal errors: [math](../../src/engine/library_math.rs),
  [statistics](../../src/engine/library_stats.rs),
  [text](../../src/engine/library_text_extra.rs). They run
  in every build.
- [Source tests](../../tests/library_extended_source.rs) check the example in the
  native runner and the playground engine, check-time rejection of wrong
  kinds and arity, `try` recovery without changing inputs, and limits that
  stop the run even inside `try`. With ordinary features the same test
  checks that the names stay unknown and nothing runs. CI runs the feature
  through `cargo test --locked --all-features`.
- [Documentation example tests](../../tests/library_reference_examples.rs) also
  run the inline examples with and without the candidate feature.
