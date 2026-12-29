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
- **Bounded limits**: Output capacity is bounded by `a.limits()` (`SetLimits`); exceeding `max_items` during `union` fails cleanly without partial state escaping.
