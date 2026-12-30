# Versioned Compatibility Corpus (Proposal)

Part of #277.

## Goal
Define a versioned compatibility corpus of canonical source, independently observed diagnostics/acceptance outcomes, and separately stored expectations for:
- Approved ViLok grammar
- Documented legacy compatibility aliases (`stop repeating`, `skip this item`, `count from ... to ... as place`)
- Explicitly disabled proposal-only syntax (for example `choose x when 1`)

## Real vs. Proposal-Only Feature Combinations
- **Real Cargo feature flags** (enabled by default in `Cargo.toml`, opt-out via `--no-default-features`): `candidate-dictionaries`, `candidate-tables`, `candidate-tuples`, `candidate-sets`, `candidate-queues`.
- **Proposal-only (not real Cargo features, disabled by default):** unapproved syntax such as `choose ... when ...`.

## Observation Model
The prototype adapter in `src/versioned_compatibility_corpus_prototype.rs` calls `vilok::engine::check(source)` directly and returns an `ObservedOutcome` (`Accepted` or `Rejected(diagnostic)`). Tests compare `ObservedOutcome` against a separately stored `ExpectedOutcome`, including a negative control where a deliberately wrong expectation must fail.

## Coordination
- Coordinates with **#71** (shared native CLI and real WebAssembly conformance corpus) and **#227** (native/WASM standard-library conformance and budget fixtures).
- Focuses strictly on compatibility across feature combinations and future version decisions without duplicating native/WASM library fixtures.

## Constraints
- Proposal-only design; no release changes and no new syntax enabled.
- Reuses `vilok::engine::check` (`#![forbid(unsafe_code)]`, pure Rust, no new dependencies, no host capabilities).