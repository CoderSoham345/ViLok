# High-Precision Exact `Number` Compatibility Plan (Proposal-Only)

**Status:** Proposal-only design exploration and offline isolated Rust prototype for Issue #204. Does **not** replace `src/decimal.rs`, does **not** alter existing `Number` programs, and does **not** approve new source syntax.

## Goal

Explore how ViLok's existing bounded `BigDecimal` prototype (`src/big_decimal_prototype.rs`) can integrate cleanly with approved `Number` operations (`src/decimal.rs`), canonical display, division/rounding rules, and host-selected precision budgets — without introducing dependencies, binary floats, `unsafe` code, or silent truncation.

## Compatibility Matrix (Verified by Offline Prototype)

Implemented in `src/high_precision_number_compat_prototype.rs` and verified in `tests/high_precision_number_compat_prototype.rs`:

| Capability | Current `Number` (`src/decimal.rs`) | High-Precision Prototype (`CompatSession`) | Compatibility Guarantee |
| --- | --- | --- | --- |
| Canonical form & display | Shortest base-ten, no negative zero (`1.00` -> `1`, `-0.0` -> `0`) | Identical shortest base-ten display via `BigDecimal::Display` | Byte-for-byte identical for every representable `Number` |
| Exact `+`, `-`, `*`, compare | Exact in `[-2^63, 2^63)`, scale `<= 18` | Exact within host `Limits { digits, places, work }` | Agrees bit-for-bit on all in-range `Number` inputs |
| Default division (`/`) | Half-away-from-zero to `DIVISION_SCALE = 10` | `div_default` uses host `default_division_places` (10 in baseline & default presets) | Agrees bit-for-bit when host selects `default_division_places = 10` |
| Explicit division precision | Not applicable on `Number` | `div_to_places(lhs, rhs, places)` bounded by host `limits.places` | Matches approved `BigDecimal` division rule |
| Explicit rounding (`round x to N places`) | Half-away-from-zero, `0..=18`, single rounding | `round_to_places` divides by exact `1` to `places` (half-away-from-zero, single rounding) | Agrees bit-for-bit on all `0..=18` ties (`1.005`, `-1.005`, `2.5`, `-2.5`) |
| Widening (`Number -> BigDecimal`) | N/A | `widen_number(Decimal)` (requires host `digits >= 37, places >= 18`) | Lossless; fails cleanly if host configured a narrower budget |
| Narrowing (`BigDecimal -> Number`) | N/A | `narrow_to_number(&BigDecimal)` via canonical text + `Decimal::parse` | Never truncates or rounds implicitly; returns structured `CompatError::NarrowingFailed(DecimalError)` |
| Host-selected budgets | Fixed `i128` + `MAX_SCALE = 18` | `PrecisionBudget { limits, default_division_places, run_work_budget }` | Host-only configuration; cumulative work checked before allocation; programs cannot override |

## Why Two Distinct Modes Stay Clean

1. **No silent behavior drift for existing programs:** `Number` keeps its fixed 32-byte stack representation, zero-allocation hot path, and `[-2^63, 2^63)` / 18-place bounds.
2. **Explicit boundaries when crossing domains:** Widening is lossless; narrowing requires either an already in-range value or an explicit `round_to_places` step by the caller before narrowing.
3. **Host-selected precision budgets:** Hosts can choose `compat_number_baseline()` (37 digits, 18 places, 10 division places), `high_precision_default()` (1,024 digits/places, 32M cumulative work, 10 default division places), or a custom budget (e.g., 20 default division places) without changing source code.

## Open Decisions Before Any Engine Wiring (Proposal-Only)

- **Mode selection:** Whether high-precision `Number` remains an opt-in host runtime mode, stays a distinct `BigDecimal` kind, or gains explicit conversion phrases.
- **Default `/` precision in high-precision mode:** Keeping `10` for strict `Number` compatibility vs requiring explicit places (as currently approved for `BigDecimal`).
- **Cumulative work accounting:** Harmonizing `CompatSession`'s cumulative work counter with `run_with_big_decimal_work` in `src/engine/big_decimal.rs`.

## Verification

```sh
cargo test --locked --test high_precision_number_compat_prototype
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
```
