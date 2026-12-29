# Checked Whole-Number Helpers (Proposal)

> **Status:** Proposal-only design document and synthetic in-memory prototype (Part of #214, building on #146 and coordinating with #194). No public grammar changes or existing language behavior modifications are included.

## Scope & Coordination

- Builds on **#146** (gcd, lcm, and divisibility) using the approved decimal number model (scaled: i128, scale: u32).
- Coordinates with **#194** (clamp and interval validation) and does not reimplement clamping.
- Pure in-memory safe Rust only (#![forbid(unsafe_code)], UTF-8 without BOM); no dependencies, JS/TS, or I/O.

## Supported Helpers

- `gcd(a, b)` — non-negative greatest common divisor; `gcd(0, 0) = 0`.
- `lcm(a, b)` — non-negative least common multiple; `lcm(0, x) = 0`; checked division-before-multiply prevents avoidable overflow.
- `sign(n)` — returns `-1`, `0`, or `1`.
- `is_divisible(a, b)` — exact divisibility check; rejects zero divisor explicitly.
- `is_even(n)` / `is_odd(n)` — parity checks.

## Validation & Error Classification

- **Whole-number guard:** Rejects fractional decimal values (where the fractional part is non-zero).
- **Zero divisor:** Explicitly rejected by `is_divisible`.
- **Overflow & resource limits:** `abs(i128::MIN)`, `lcm` overflow, and `max_steps` exhaustion fail atomically and are marked uncatchable so `try` cannot swallow them.

## Prototype Location

- `src/whole_number_helpers_prototype.rs` — isolated, dependency-free, `#![forbid(unsafe_code)]` prototype.
- `tests/whole_number_helpers_prototype.rs` — deterministic Cargo integration tests.
