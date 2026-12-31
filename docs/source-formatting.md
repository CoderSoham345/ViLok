# Deterministic Source Formatting (Proposal)

Part of #275. Proposal-only design; no automatic in-place overwriting, no new syntax, no new dependencies, and no new host capabilities.

## Goal
Normalize indentation and horizontal spacing for approved ViLok programs while strictly preserving:
- String literal contents (verbatim, never trimmed or reflowed)
- Comments (verbatim text and line position)
- Program meaning and candidate status

## Approach (Parser-Aware, No Regex Rewriting)
1. **Pre-check with `vilok::engine::check`:** Invalid source is rejected immediately with no partial output.
2. **Line-structure formatter:** Recomputes deterministic 2-space indentation from ViLok block keywords (`if`, `repeat`, `while`, `for`, `try`, `task`, `count`, `else`, `catch`, `otherwise`, `end`) and collapses redundant outer whitespace outside quoted string literals and `note` comments.
3. **Parser-aware round-trip verification:** Re-runs `vilok::engine::check` on the formatted output to confirm the formatted program remains accepted with identical validity before returning it.
4. **Idempotence:** Formatting an already formatted program produces the exact same bytes (`format(format(src)) == format(src)`).

## Constraints
- Read-only pure function returning `Result<String, String>`; never overwrites files.
- `#![forbid(unsafe_code)]`, pure Rust, no new dependencies, and no host capabilities.
- Bounded input size (`MAX_FORMAT_BYTES`) and bounded nesting depth (`MAX_FORMAT_DEPTH`).
## Limitations & Scope
This proposal-only prototype demonstrates conservative line-ending normalization (\r\n -> \n) and deterministic trailing-newline handling without adding extra blank lines on repeated runs. It does **not** perform full AST-level or parser-aware semantic equivalence proofs—validity checks alone do not prove semantic equivalence.