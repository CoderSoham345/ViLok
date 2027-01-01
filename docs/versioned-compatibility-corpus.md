# Versioned Checked-Language Compatibility Corpus (Proposal)

Completes the implementation work described in #277. The checker-only first
slice in [#298](https://github.com/sazid63/ViLok/pull/298) established an
independent observation model; its four original tests remain. V1 adds
canonical source, complete runtime outputs and diagnostics, and actual Cargo
feature-profile coverage. This corpus is a compatibility baseline, not a
language release, approval of new syntax or new host capability.

## V1 baseline

The corpus identifier is `v1-2027-01-01`, independent of the ViLok package
version and the pure-library catalog version. [The fixture
manifest](../tests/compatibility_corpus/v1.rs) records a stable case ID,
category, source file, synthetic input, expected outcome and any ordered
feature gates. All 24 canonical programs live in
[`tests/compatibility_corpus/v1/`](../tests/compatibility_corpus/v1/).
Expectations are maintained separately from source and observation; running
the test never generates or overwrites a golden.

| Category / probe | Covered |
| --- | --- |
| Approved core grammar | Typed binding and constant, exact arithmetic, numeric ranges, loop exits, typed task with stdin, recoverable data error, record/list processing, text normalization, typed task map/filter, median, conditional/while/until/downward range and no-result task |
| Deliberate legacy aliases | Canonical and legacy versions of the same loop; `count from ... as`, `skip this item`, `stop repeating` must produce identical output |
| Rejected proposals | `choose x when 1` and source-level `use tasks from` checked as unavailable, regardless of build; the latter remains a proposal even with native host-selected task files |
| Actual approved feature gates | Fixed arrays and matrices, nested scalar values, BigDecimal, typed dictionaries, tables, tuples, ordered sets, priority queues |
| Partial compositions | Dictionary/table, fixed array/tuple, queue/set and nested values/BigDecimal require both feature gates and demonstrate scalar composition |
| Closed library version boundary | An approved 1.2.0 name is available with the pure library; one older alias is rejected by default and is callable only with the extended feature |
| Failure phases | Checker rejection before any output versus a runtime failure with exact preceding output; catch recovery is a separate successful case |

The eight approved data-model feature names retain historical `candidate-*`
spelling in Cargo but are enabled in normal builds. The pure library is also
enabled by default. The extended alias remains candidate-only despite being
callable in an explicitly opted-in host build.

## Observation and comparison

The adapter in
[`src/versioned_compatibility_corpus_prototype.rs`](../src/versioned_compatibility_corpus_prototype.rs)
calls the real `vilok::engine::check`. For execution, it runs only a checked
program with fresh default host budgets, supplied input and an in-memory
output buffer; it never reads the expected outcome. The original checker
fragment comparator remains for #298. V1 stores and compares the entire
output or diagnostic, not just a boolean acceptance result. A runtime
rejection has a distinct outcome including its preceding output and exact
diagnostic. The checker result is independently observed for every fixture.
A wrong output, diagnostic, phase or partial output makes the negative
controls fail comparison.

Each fixture's gate list is ordered by its first requiring statement. In a
partial build, the first gate disabled by the actual compile-time Cargo
configuration selects a separately stored check-rejection golden. No
synthetic feature flags are passed into the checker or interpreter. The
manifest also verifies Cargo's implications: the pure library enables
dictionaries, tables and nested-collection support; the extended library
implies the pure library.

The [integration harness](../tests/versioned_compatibility_corpus_prototype.rs)
reports the corpus version, case ID, feature profile, expected and observed
values on a mismatch. A representative subset separately uses the real
native binary's `check` and `run` commands, verifies exit status,
stdout/stderr and ensures a checker-rejected script produces no stdout.
All 24 cases go through the Rust checker and runtime observer in every build.

## Real feature profile matrix

Run this target in an ordinary checkout:

```sh
cargo test --locked --test versioned_compatibility_corpus_prototype
cargo test --locked --no-default-features --test versioned_compatibility_corpus_prototype
cargo test --locked --all-features --test versioned_compatibility_corpus_prototype
```

For the additional profiles below, run
`cargo test --locked --no-default-features --features FEATURES --test versioned_compatibility_corpus_prototype`,
substituting the listed feature string for FEATURES. These are independent
real Cargo builds, not mocked flags.

| FEATURES | Boundary exercised |
| --- | --- |
| `candidate-fixed-collections` | Fixed array succeeds, tuple composition rejects its second missing gate |
| `candidate-nested-collections` | Nested scalar succeeds, BigDecimal composition rejects |
| `candidate-big-decimal` | BigDecimal succeeds without nested values |
| `candidate-dictionaries` | Dictionary succeeds, table composition rejects |
| `candidate-tables` | Table succeeds without dictionaries |
| `candidate-tuples` | Tuple succeeds without fixed collections |
| `candidate-sets` | Set succeeds without a queue |
| `candidate-queues` | Queue succeeds, set composition rejects |
| `candidate-library` | Library plus implied dictionary, table and nested features; alias remains rejected, unrelated flags remain off |
| `candidate-library-extended` | Opt-in alias succeeds with its implied features, unrelated flags remain off |
| `candidate-fixed-collections,candidate-tuples,candidate-queues,candidate-sets` | Mixed partial build exercises both paired compositions while dictionary, table, nested, BigDecimal and library stay off |

The existing [Check ViLok CI workflow](../.github/workflows/check.yml) runs
the corpus on Windows, macOS and Linux under default, legacy opt-out,
standalone, mixed, library and all-feature profiles. This is representative
boundary coverage, not an exhaustive powerset of every feature.

## Extending a version

Follow the decisions and feature inventory before adding a fixture.
For a new compatibility baseline, retain V1's files and expectation
manifest; add a versioned manifest and explicit expectations for changed
behavior, with the relevant approved decision. Do not silently regenerate
goldens or label a rejected proposal as approved. An intentional diagnostic
change must be reviewed as a compatibility change rather than making tests
accept arbitrary diagnostics. The old checker-only tests are retained to
preserve the contributor's initial slice.

## Coordination and constraints

- [#71](https://github.com/sazid63/ViLok/issues/71) owns native CLI and actual
  browser WebAssembly conformance; [#227](https://github.com/sazid63/ViLok/issues/227)
  owns standard-library family/parity and resource-budget coverage. See
  [parity testing](parity-testing.md). The two library probes here check
  **availability** across build features; they do not replicate library
  semantics, resource tests or the actual browser worker.
- This harness does not claim browser/WASM validation; use the independent
  parity harness for that.
- No release version, language spelling, public feature status, dependency,
  host permission or interpreter behavior is changed by this corpus.
- The fixtures contain no real personal data and no external operations.
