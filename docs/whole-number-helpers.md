# Checked Whole-Number Helpers (Proposal)

> **Status:** Proposal-only design document and synthetic in-memory prototype (Part of #214, Part of #225, building on #146 and coordinating with #194). Keep #225 open until source-level integration and examples are ready.

## Scope & Reuse

- Reuses **#146** (src/integer_math_prototype.rs): `ExactNumber`, `MathError`, `MathErrorKind`, `MathLimits`, `gcd`, `lcm`, and `is_divisible` directly rather than defining a competing numeric model.
- Adds `sign`, `is_even`, and `is_odd` on top of `ExactNumber`
- Coordinates with **#194** (clamp and interval validation) and does not reimplement clamping.
- Pure in-memory safe Rust only (#![forbid(unsafe_code)], UTF-8 without BOM); no dependencies, JS/TS, or I/O.

## Zero Rule for `lcm` & Validation

- Both operands of `lcm(a, b)` are **validated first** as whole numbers (rejecting fractional operands and `i128::MIN` overflow) before applying `lcm(0, x) = 0`
- `gcd(0, 0) = 0`; `is_divisible` rejects zero divisors explicitly.
- Overflow and `max_steps` exhaustion fail atomically and are marked uncatchable so `try` cannot swallow them.

## Prototype Location

- `src/whole_number_helpers_prototype.rs` — thin wrapper re-exporting #146 helpers plus `sign`, `is_even`, and `is_odd`
- `tests/whole_number_helpers_prototype.rs` — deterministic Cargo integration tests.

## Source candidate (#225)

The default-off `candidate-whole-number-library` feature exposes six checked calls in the existing `math` namespace: `math.gcd`, `math.lcm`, `math.sign`, `math.is_divisible`, `math.is_even`, `math.is_odd`. They reuse the #146 and #254 primitives, including a per-division run-wide meter. Operands are ordinary whole Numbers; fractional inputs and zero divisors are recoverable data errors, while unrepresentable results and exhausted work are fatal. No unrelated primality or clamp feature is included. Run `cargo run --locked --features candidate-whole-number-library -- run examples/candidates/whole-number-planning.vilok`. Candidate names are not enabled by default or by the older alias feature.
