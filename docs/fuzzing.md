# Adversarial fuzz testing

ViLok runs programs written by people and by AI, so the checker and runner must treat every source file and every answer as hostile. The adversarial suite in [`tests/adversarial_fuzz.rs`](../tests/adversarial_fuzz.rs) throws thousands of broken, oversized and tricky inputs at the shared Rust engine on every `cargo test --locked` run. It needs no extra tools, no nightly Rust and no new dependencies, and it runs the same way on Windows, macOS and Linux.

It is a guardrail, not a proof. Passing it means no known invariant broke for the cases it tried.

## What it checks

Each case is checked and, if the checker accepts it, run against fixed answers with tight host budgets. The case runs on its own thread with a fixed stack and a panic guard, so one bad case reports a clear failure instead of stopping the whole suite.

| Invariant | Why it matters |
| --- | --- |
| Checking and running never panic or overflow the stack | A crash in the browser worker or an embedding host is a denial of service |
| Output never exceeds the host output budget | A short program must not flood a terminal or tab |
| The same source and answers give the same result and bytes twice | Diagnostics and output must not depend on hash order or timing |
| With half the output budget, output is a prefix of the full output and the run reports an error | Budgets cut cleanly and never report a cut run as a success |
| Error messages stay small | Errors must not echo an unbounded answer back |
| The bounded reader never returns more than the source budget, and never refuses valid text inside it | The reader is the first trust boundary |

## Strategies

| Test | What it generates |
| --- | --- |
| `mutated_programs_never_crash_or_escape_budgets` | Every example and design preview program, with lines deleted, duplicated, swapped, cut, re-indented or spliced with lines from other programs, and words swapped for hostile ones (huge numbers, `1,000`, `2.5e3`, empty and right-to-left text, lone brackets, block words) |
| `generated_programs_never_crash_or_escape_budgets` | Well-formed programs from a small grammar: nested `if`, `repeat`, `for each`, `repeat while` and `try` blocks, lists, joined text, questions and a chain of 20 tasks that passes the call-depth limit. Half are then mutated so error paths are reached from valid programs |
| `hostile_answer_streams_never_crash_or_escape_budgets` | Programs that ask questions, fed invalid UTF-8, split characters, lone `\r`, CRLF, answers one byte over the limit, blank floods and random bytes |
| `raw_source_bytes_never_crash_the_reader_or_checker` | Real programs cut at random lengths around the source budget, with random byte flips and an optional byte order mark, read through `budget::read_source` |
| `browser_and_terminal_runners_agree` | Generated and mutated programs run through the playground runner and the terminal runner with the same budgets. Both must give the same result, bytes and message, except that the browser stops cleanly at its 256 KiB cap |
| `deepest_allowed_nesting_fits_the_wasm_stack` | The deepest program the limits allow: 16 nested task calls, each with 32 nested blocks and 32 levels of brackets. One more call, one more block and 5,000 brackets must each stop cleanly |
| `regression_corpus_replays` | Every file in [`tests/fuzz-corpus`](../tests/fuzz-corpus), each pinned to an exact result |
| `recursive_task_cycle_is_reported_in_source_order` | The same recursive program checked 64 times must name the same cycle |

## Stack headroom

The browser worker runs the engine as `wasm32-unknown-unknown`, whose default stack is 1 MiB. Release builds of the suite run every case on a 1 MiB thread, so a change that makes parser or runner frames much larger fails here before it can crash a browser tab. Debug builds use 4 MiB because unoptimized frames are several times bigger and differ between platforms.

Measured on Linux x86_64 with Rust 1.100.1, the deepest allowed program needed between 256 KiB and 384 KiB in a release build and between 896 KiB and 1 MiB in a debug build. Windows and macOS frame sizes were not measured. Set `VILOK_FUZZ_STACK` (in bytes) to measure another limit.

## Run it longer

The default run is small enough for the three-platform CI. For a longer local search, raise the case count and try new seeds. Release builds are much faster.

```sh
VILOK_FUZZ_CASES=20000 VILOK_FUZZ_SEED=7 cargo test --release --locked --test adversarial_fuzz
```

On Windows PowerShell:

```powershell
$env:VILOK_FUZZ_CASES = "20000"; $env:VILOK_FUZZ_SEED = "7"; cargo test --release --locked --test adversarial_fuzz
```

`VILOK_FUZZ_CASES` sets the cases for each strategy. `VILOK_FUZZ_SEED` is a whole number; the same seed always produces the same cases on every platform.

## When a case fails

The failure names the strategy, the case number and the seed, and saves the source and answers as `vilok-fuzz-STRATEGY-SEED-CASE.vilok` and `.answers` in the system temporary folder. Replay it with:

```sh
cargo run -- run path/to/vilok-fuzz-generated-4-102.vilok < path/to/vilok-fuzz-generated-4-102.answers
```

Then shrink it by hand to the smallest program that still fails, fix the engine, and add the small program to `tests/fuzz-corpus`. The first line must say what should happen:

```text
note expect check error: is a number, so it cannot be a name
```

or

```text
note expect output: first line\nsecond line
```

If a case looks like a real security problem rather than a crash on broken input, such as escaping a budget, reaching the host or leaking an answer, report it privately as [SECURITY.md](../SECURITY.md) explains instead of adding it to the public corpus.

## What it found

The first runs of this suite found two engine bugs. Both are fixed with regression tests.

1. **A checker panic.** `set 2.5 to 1` reached an `unreachable!` in the name check and crashed the checker instead of reporting an error. It now says `'2.5' is a number, so it cannot be a name.`
2. **A diagnostic that changed between runs.** The recursive-task check walked tasks in hash order, so the same program could name `'chain_c' -> 'chain_d' -> …` once and `'chain_f' -> 'chain_c' -> …` the next time. Tasks are now walked in source order.

After those fixes, four seeds of 15,000 cases per strategy passed in a release build, and the browser and terminal runners agreed on 8,000 cases for each of two seeds.

## Limits of this suite

- It is a mutation and grammar fuzzer, not coverage-guided. A coverage-guided `cargo-fuzz` target would search deeper but needs nightly Rust and a new dependency, which need Sajid's approval.
- It does not measure memory. A 980 KB source of 140,000 `show 1` lines still peaks at about 84 MiB on Linux because the parser stores every step; see [security testing](security-testing.md#reading-the-results).
- It does not run the browser worker itself; it exercises the same Rust engine the worker uses.
- The grammar generator covers the core commands, lists, text and tasks. Records, tables, dictionaries, sets, queues and the library are reached only through the mutated examples.
