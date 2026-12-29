# Unified Formatting & Named Placeholder Surface (Proposal)

> **Status:** Proposal-only design document and synthetic in-memory prototype (Part of #214, building on #128 and #245). No public grammar changes or existing language behavior modifications are included.

## Candidate Syntax (Discussion Only)

One consistent, non-executable template grammar for text, exact numbers, alignment/padding, decimal precision, and named placeholders:

- `{{name}}` — plain placeholder substitution.
- `{{amount:2}}` — exact decimal precision (rounds display only; never mutates numeric semantics).
- `{{label:<10}}` / `{{label:>10}}` — left/right padding to width with spaces.
- `{{item:^8}}` — center padding to width with spaces.
- `\{\{` — escaped literal opening brace pair (matches the single spelling in `docs/template-fill.md`).

## Validation & Non-Execution Rules

- **Single-pass literal replacement:** Replacement values containing `{{...}}` remain literal text and are never re-parsed or executed as code.
- **Clear English diagnostics:** Rejects unclosed `{{`, empty `{{}}`, missing keys, duplicate/unrecognized placeholders, unsupported format options, invalid padding widths, invalid precision, and type mismatches.
- **Currency-like display & Unicode:** Prefix/suffix symbols (e.g., `$`, `₹`, `€`) and multi-byte UTF-8 remain literal text outside placeholders.

## Pre-Allocation Bounds & Atomic Failures

Enforces host-selected limits before allocating:
- `max_input_bytes`
- `max_output_bytes`
- `max_placeholders`
- `max_padding_width`
- `max_steps`

Overflow or limit exhaustion fails atomically and is marked uncatchable so `try` cannot swallow resource termination.

## Prototype Location

- `src/unified_format_prototype.rs` — isolated, dependency-free, `#![forbid(unsafe_code)]` prototype.
- `tests/unified_format_prototype.rs` — deterministic Cargo integration tests.

## Comparison with Existing Formatter (src/format_prototype.rs)

- `src/format_prototype.rs` exposes `format_bounded`, `is_valid_identifier`, `FormatValue`, `ExactDecimal`, and `FormatError`.
- This prototype keeps the proposal-only single-pass surface isolated and adds preflight remaining-output-allowance checks before cloning `FormatValue::Text` in both plain and formatted/padded branches.
