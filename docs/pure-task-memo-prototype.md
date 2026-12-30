# Pure Typed Task Memoization (Proposal, Disabled by Default)

Part of #ISSUE_NUM.

## Goal
Explore whether repeated calls to demonstrably pure typed tasks can reuse results without altering observable behavior, error ordering, or budget semantics.

## Coordination
- Coordinates with the existing task model and **#203** (bounded instruction representation for pure checked programs).
- Design/prototype only and **disabled by default**.

## Key Invariants
1. **Purity Eligibility:** Only tasks marked demonstrably pure are eligible for lookup/insertion.
2. **Error Ordering Parity:** Errors and validation failures occur in the exact same order as the no-cache reference runner.
3. **Budget Semantics:** Cache hits still account for the full deterministic step/allocation budget cost so budget exhaustion occurs at the exact same call as the no-cache reference.
4. **Explicit Bounds:** Fixed maximum entry count with deterministic FIFO eviction and small in-memory examples only.

## Constraints
- Proposal-only design; no new syntax enabled, no release changes.
- Pure Rust, `#![forbid(unsafe_code)]`, no new dependencies, and no host capabilities.