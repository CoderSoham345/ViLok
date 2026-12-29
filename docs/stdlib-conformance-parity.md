# Standard Library Conformance, Parity & Resource-Budget Suite (Proposal)

> **Status:** Proposal-only design doc and isolated safe-Rust prototype (Part of #214, extending #71 and #155). No public grammar changes or existing language behavior modifications are included.

## Coverage Matrix

Deterministic end-to-end fixtures covering every connected library family:
- **JSON / CSV round trips:** Escaping, commas/quotes, nesting limits, malformed input rejection.
- **Unicode & text:** Multi-byte UTF-8 round trips, character-count safety, empty/whitespace edge cases.
- **Exact numbers:** Checked decimal arithmetic, scale preservation, overflow and division-by-zero parity.
- **Date boundaries:** Leap-year validation (2024 vs 2026), month/year rollover, invalid calendar date rejection.
- **Collections & cumulative budgets:** Repeated calls sharing a single `SharedBudget` (`max_items`, `max_steps`, `max_alloc_bytes`); exhaustion fails atomically and is uncatchable under `try`.

## Native vs. Real Browser Worker Parity Status

- **Native Rust tests:** Verified locally via `cargo test --locked --test stdlib_conformance_prototype` and `cargo test --locked`
- **Real browser worker checks:** **Not executed** in this isolated pure-Rust prototype PR (no JS/TS or browser automation added). Any WASM worker parity run should be executed against the existing #71 harness when source integration lands.

## Prototype Location

- `src/stdlib_conformance_prototype.rs` — isolated, dependency-free, `#![forbid(unsafe_code)]` conformance harness.
- `tests/stdlib_conformance_prototype.rs` — deterministic Cargo integration tests.
