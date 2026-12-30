# Versioned Compatibility Corpus (Proposal)

Part of #ISSUE_NUM.

## Goal
Define a versioned compatibility corpus of canonical source, expected diagnostics, and expected outputs for:
- Approved grammar
- Deliberate legacy aliases
- Explicitly disabled proposal syntax

## Coordination
- Coordinates with **#71** (shared native CLI and real WebAssembly conformance corpus) and **#227** (native/WASM standard-library conformance and budget fixtures).
- Focuses strictly on compatibility across feature combinations and future version decisions without duplicating native/WASM library fixtures.

## Constraints
- Proposal-only design; no release changes and no new syntax enabled.
- Reuses existing bounded types and pure Rust operations (`#![forbid(unsafe_code)]`, no new dependencies, no host capabilities).