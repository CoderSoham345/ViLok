# Standard-library conformance and host parity (#227)

The native CLI and the real playground WASM worker run the same source, via [the parity runner](../scripts/check-parity.py) and [fixture manifest](../tests/parity/fixtures.json). Use the [setup and reproduction steps](parity-testing.md). The six standalone `.vilok` files next to the manifest complement the existing examples. For a successful standalone run, result text must match the expected output exactly on each host; the worker's UI status is not program output. Negative cases require the same diagnostic fragments and reject forbidden effects.

| Fixture | What it checks |
| --- | --- |
| stdlib_csv_json_quoted_unicode | JSON-encoded Unicode and commas inside a quoted CSV cell; repeated encode/decode; typed Number/boolean columns; result independence. |
| stdlib_exact_division_bounds | One-third, negative sixths and ten-place half ties; signed endpoints; recoverable overflow and divide by zero. |
| stdlib_text_units_repeated | Scalar indexing and slice, exact kg↔g conversions through the registered text and units families. |
| stdlib_malformed_structured_inputs | Bad CSV header and malformed JSON recover; the original input table survives unchanged. |
| stdlib_reject_wrong_kind | A library type error stops checking before any output. |
| stdlib_cumulative_work_stop | Individually valid repeated pattern matches exhaust the shared run budget; neither the catch arm nor the statement after it executes. |

On Windows the real Chrome worker and native CLI passed all 43 fixtures. This is not a claim about browsers or platforms not exercised. The existing unknown-function fixture still rejects unregistered host capabilities before execution. No syntax, budget, runtime or permissions were changed.

Cargo also runs isolated regressions through `cargo test --locked --test stdlib_conformance_prototype`: raw JSON, multiline CSV containing doubled quotes and Unicode, encode/decode byte boundaries, leap-day/year-end date arithmetic, and cumulative accounting. Calendar dates are still **prototype-only**; they were not exercised through nonexistent public browser syntax.
