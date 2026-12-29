# Bounded Template Interpolation (`fill template`) Proposal

> **Status:** Proposal-only design document and synthetic in-memory prototype. No public grammar changes or existing language behavior modifications are included.

## Candidate Syntax (Discussion Only)

```text
set msg to fill template "Hello, {{name}}! You scored {{score}}." with details
```

## Design & Compatibility Rules

- **Single-pass literal replacement only:** Replaces `{{key}}` tokens from an explicit key/value map. No nested/recursive expansion, expressions, loops, conditionals, regex, or file/env access.
- **Escaping compatibility:** `\{\{` (or `\{{`) emits a literal `{{` and `}}` outside a placeholder emits literal `}}`, avoiding conflicts with the existing formatting proposal.
- **Readable diagnostics:** Clear English errors for unclosed `{{`, empty `{{}}`, and missing keys.
- **Non-executable values:** Replacement values containing `{{...}}` remain literal text and are never re-parsed.

## Host Resource Limits & Atomic Failures

- `max_input_bytes` — bounds template input length before scanning.
- `max_output_bytes` — bounds resulting output length before allocation.
- `max_placeholders` — bounds the number of placeholder substitutions.

Limit exhaustion fails atomically and is marked uncatchable so `try` cannot swallow resource termination.

## Prototype Location

- `src/template_fill_prototype.rs` — isolated, dependency-free, `#![forbid(unsafe_code)]` prototype.
- `tests/template_fill_prototype.rs` — deterministic Cargo integration tests.
