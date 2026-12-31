# Pure Typed Time and Duration Surface

Part of #214. Builds directly on #125 (`src/duration_prototype.rs`) and #151 (`src/time_prototype.rs`).

Status: candidate design and safe-Rust integration surface (no approved surface syntax changes in `docs/decisions.md` yet).

## Existing Prototype Reuse

- **`src/duration_prototype.rs` (#125):** `DurationError`, `DurationLimits` (`new`, `validate`), `DayDuration` (`from_whole_unit`, `from_days`, `days`, `add`, `sub`, `format_english`), `plus_duration`, `minus_duration`, `duration_between`.
- **`src/time_prototype.rs` (#151):** `TimeErrorKind`, `TimeError` (`is_uncatchable`), `TimeLimits`, `TimeOfDay` (`from_hms`, `to_hms`, `format_hhmmss`, `add_seconds`), `UtcOffset` (`from_minutes`, `to_seconds`), `OffsetDateTime` (`new`, `add_minutes`, `convert_offset`), `hours_to_seconds`.

## Semantics and Boundaries

- **Explicit construction & conversion:** `TimeOfDay`, `UtcOffset`, `OffsetDateTime`, and `DayDuration` remain strictly distinct types with checked constructors. No implicit coercion, clock reads, tzdata, or platform locale.
- **Arithmetic across midnight:** `TimeOfDay::add_seconds(delta_seconds)` returns `(wrapped_time, day_carry)` so forward and backward crossings across `00:00:00` / `23:59:59` expose the exact elapsed day offset.
- **Fixed-offset semantics:** `UtcOffset::from_minutes` validates `-840..=840` (`-14:00..=+14:00`), and `OffsetDateTime::convert_offset` shifts deterministically by fixed offset difference without DST or tzdata lookups.
- **Negative & overflow handling:** Negative `DayDuration` values are supported within `DurationLimits`. All arithmetic uses checked operations; `TimeErrorKind::ArithmeticOverflow` and `TimeErrorKind::DateOutOfBounds` are marked `is_uncatchable() == true`.
- **Coordination:** Leaves interval merging for local schedules to #200.

## Verification

```text
cargo test --locked --test time_duration_stdlib
cargo test --locked --test markdown_links
cargo test --locked --test project_policy
```
