# Standard Library Conformance, Parity & Shared-Budget Harness (Proposal)

> **Status:** Proposal-only design doc and conformance harness (Part of #214, Part of #227, extending #71 and #155). Keep #227 open until full native/WASM parity fixtures are in place.

## Reused Existing Prototypes

Rather than reimplementing library helpers, `src/stdlib_conformance_prototype.rs` wires directly into:
- `src/json_prototype.rs` (`parse_json`, `format_json`, `JsonVal`, `JsonError`)
- `src/csv_prototype.rs` (`decode_csv`, `encode_csv`, `CsvSchema`, `CsvLimits`)
- `src/date_prototype.rs` (`CalendarDate`)
- `src/resource_accounting_prototype.rs` (`ResourceAccountant`, `ResourceLimits`, `ResourceErrorKind`)

## Coverage

- **JSON round trips:** `parse_json` -> `format_json` -> `parse_json` including multi-byte UTF-8 (`नमस्ते`) and malformed input rejection.
- **CSV round trips:** Re-exported `decode_csv` / `encode_csv` conformance surface.
- **Date boundaries:** `CalendarDate::parse_iso`, leap-year validation (`2024-02-29` vs `2026-02-29`), and `days_between`.
- **Cumulative accounting:** `ResourceAccountant::charge_work` across repeated calls failing atomically with uncatchable errors.

## Native vs. Real Browser Worker Parity Status

- **Native Rust tests:** Verified locally via `cargo test --locked --test stdlib_conformance_prototype` and `cargo test --locked`
- **Real browser worker checks:** **Not executed** in this isolated pure-Rust PR (no JS/TS added).
