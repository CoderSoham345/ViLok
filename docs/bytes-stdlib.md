# Bounded Byte Sequences and Explicit Text Encodings

Part of #222 and #214. Builds on #127 and `src/bytes_prototype.rs`.

Status: candidate design and safe-Rust integration surface (no approved surface syntax changes in `docs/decisions.md` yet).

## Existing Prototype Reuse (`src/bytes_prototype.rs`)

- **`ExactDecimal`** — `integer`, `new`, and `to_exact_byte(self, one_based_index)`
- **`BytesError`** — deterministic error value for invalid bytes, encoding failures, bounds violations, and limit exhaustion
- **`ByteSeq`** — `from_decimals`, `from_utf8_text`, `to_utf8_text`, `byte_len`, `byte_at_one_based`, `as_slice`

## Rules and Semantics

- **No implicit text coercion:** `ByteSeq` stays strictly distinct from text. Conversions are always explicit.
- **Strict UTF-8:** `from_utf8_text` and `to_utf8_text` encode valid Rust text and validate decoded byte data strictly via `std::str::from_utf8`; invalid byte sequences fail deterministically. Invalid bytes are never silently replaced with `U+FFFD`.
- **Hex representation (candidate):**
  - **Encoding (`to_hex`):** Lowercase ASCII hex (`0-9`, `a-f`), two characters per byte, no separators or prefix.
  - **Decoding (`from_hex`):** Accepts `0-9`, `a-f`, `A-F`. Whitespace, prefixes (`0x`), odd lengths, and non-hex characters are strictly rejected.
- **Core operations:**
  - **Length:** `byte_len(&self) -> usize`.
  - **Indexing:** `byte_at_one_based(&self, index: usize) -> Result<u8, BytesError>` (matches `bytes_prototype.rs`).
  - **Concatenation:** Checked against `max_bytes` before allocation.
  - **Slice:** Bounds-checked `(start, end)` range uses zero-based, half-open byte offsets (unlike one-based lookup); zero-length slices are allowed when `start == end <= len`.
- **Limits:** All constructors and transforms enforce `max_bytes` against the actual output byte count before allocating buffers (hex encoding consumes two output bytes per input byte). These operations are runnable Rust prototype methods only; the interpreter does not expose them. Pure in-memory safe Rust only (`#![forbid(unsafe_code)]`, no filesystem, network, shell, or cryptography).

## Verification

```text
cargo test --locked --test bytes_stdlib
cargo test --locked --test markdown_links
cargo test --locked --test project_policy
```
