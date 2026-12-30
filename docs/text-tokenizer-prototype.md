# Pure Local-Text Tokenizer (Proposal)

Part of #272.

## Goal
Propose a pure, deterministic tokenizer for local text that returns token categories and **one-based Unicode scalar (`char`) spans** for:
- `Word` (Unicode alphabetic characters, `char::is_alphabetic`)
- `Number` (Unicode numeric characters, `char::is_numeric`)
- `Whitespace` (Unicode whitespace characters, `char::is_whitespace`)
- `Punctuation` (all other Unicode scalar values, exact match)

Classification is strictly by **Unicode scalar (`char`)**, not grapheme clusters or human-language word boundaries: combining marks and symbols can be classified separately from their base letters.

## Coordination
- Coordinates with **#221** (pure Unicode text and matching library surface) and **#193** (bounded in-memory line splitting and joining helper) rather than reimplementing their helpers.
- Intended to operate cleanly on individual bounded lines or local text slices produced by those helpers.

## Exact Matching & Predictable Work Limits
- **No regex, no new dependencies, no host capabilities:** implemented purely over Rust's `str::chars()` iterator (`#![forbid(unsafe_code)]`).
- **One-based inclusive scalar spans:** `Span { start, end }` counts Unicode scalar values (`char`), starting at `1` for the first scalar. Both `start` and `end` are inclusive.
- **Exact matching:** contiguous scalars sharing the same `TokenKind` are grouped into a single token; exact slice text is preserved without case folding or normalization.
- **Predictable bounded work (atomic failure):** `TokenizerBudget { max_scalars, max_tokens }` enforces strict upper bounds. Exceeding either bound returns `Err(TokenizerError)` with no partial token list returned.

## Constraints
- Proposal-only design; no new syntax enabled and no release changes.
- Pure Rust, `#![forbid(unsafe_code)]`, no new dependencies, and no host capabilities.