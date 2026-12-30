# Bounded Algebra for Ordered Scalar Sets (Proposal #269)

## Summary
Proposes `union`, `intersection`, and `difference` for the approved homogeneous `BoundedSet` (`src/set_prototype.rs`) in an isolated pure-Rust prototype (`src/set_algebra_prototype.rs`).

## Semantics
- **Kind compatibility**: Both operands must have the same `SetKind` (`text`, `number`, or `flag`); mismatched kinds return an error.
- **Output order**:
  - `union(a, b)`: elements of `a` in insertion order, followed by elements of `b` not already in `a` in `b`'s insertion order.
  - `intersection(a, b)`: elements of `a` that also appear in `b`, in `a`'s insertion order.
  - `difference(a, b)`: elements of `a` that do not appear in `b`, in `a`'s insertion order.
- **Duplicate behavior & immutability**: Inputs are never mutated; outputs are new `BoundedSet` values with canonicalized, duplicate-free elements.
- **Bounded limits**: Output capacity and text-length budgets are inherited from the left operand via `a.max_items()` and `a.max_text_len()`. Exceeding `max_items()` or encountering a RHS text item exceeding `a.max_text_len()` during `union` returns an error cleanly without partial state escaping.
