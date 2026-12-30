# Native CLI and browser playground parity

Run `cargo build --locked`, then `cargo run --locked --bin vilok-web -- website-build`. With Python Playwright and Chrome installed, run:

```sh
python scripts/check-parity.py
```

The runner opens its own headless browser session and starts a temporary local server. It runs the same [fixtures](../tests/parity/fixtures.json) in the native CLI and the WebAssembly playground worker. The runner compares success or failure and expected output fragments. The playground can add status banners; its entire terminal is not expected to equal raw CLI stdout.

Fixtures cover exact decimals, Unicode text, lists, records, loops, nested word comparisons, stdin, failure recovery, static errors and both check-only and run modes. Approved statistics check nearest ranks, median, spread, mode ties, preservation of old list order and nonnumeric input rejected before execution. The combined approved-core fixture covers all eight decisions and the older numeric-loop spelling. An additional negative case keeps symbolic `>=` invalid; the valid nested conditional uses `is at least`.

The additional approved-source fixtures exercise fixed arrays/matrices, immutable nested values and explicit BigDecimal together, reject mixed numeric kinds and wrong leaf kinds, and check matrix bounds recovery. Run the parity harness with the default build.

The runner prints fixture names and both host outputs on a mismatch and exits nonzero. Run the ordinary Rust test suite separately. A green parity run does not by itself approve candidate syntax or publish a website.

Library conformance fixtures under `tests/parity/*.vilok` are registered by `source_file` in the same manifest. Successful new fixtures compare the complete program output on both hosts via `expected_stdout`, excluding UI banners. Negative fixtures use diagnostic fragments and `expected_absent` to rule out effects such as a catch arm executing after a resource stop. See the [coverage map and limitations](stdlib-conformance-parity.md).
