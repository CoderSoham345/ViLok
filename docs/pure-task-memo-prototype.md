# Pure Typed Task Memoization (Proposal, Disabled by Default)

Part of #276.

## Goal
Explore whether repeated calls to demonstrably pure typed tasks can reuse results without altering observable behavior, error ordering, or step-budget semantics.

## Coordination
- Coordinates with the existing task model and **#203** (bounded instruction representation for pure checked programs).
- Design/prototype only and **disabled by default**.

## Key Invariants
1. **Purity Eligibility:** Only tasks marked demonstrably pure are eligible for lookup/insertion; impure calls always bypass the cache.
2. **Error Ordering & Checked Arithmetic Parity:** Validation failures and checked arithmetic overflows (`TaskError::ArithmeticOverflow`) occur in the exact same order as the no-cache reference runner, and errors never enter the cache.
3. **Step-Budget Semantics:** Cache hits still account for the full deterministic step-budget cost so budget exhaustion occurs at the exact same call as the no-cache reference. (`Budget` currently tracks steps only.)
4. **Explicit Bounds:** Fixed maximum entry count with deterministic FIFO eviction and small in-memory examples only.

## Constraints
- Proposal-only design; no new syntax enabled, no release changes.
- Pure Rust, `#![forbid(unsafe_code)]`, no new dependencies, and no host capabilities.