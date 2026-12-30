# Immutable Typed Table Projection (Proposal)

Part of #ISSUE_NUM.

## Goal
Propose an immutable projection over typed tables that:
- Selects existing columns
- Renames selected columns
- Derives a scalar column from a pure typed task

Builds on existing typed tables (`src/table_prototype.rs`) and **#105** (`src/table_query_prototype.rs`) without duplicating filter/sort logic.

## Schema Validation & Column Order
1. **Unique output names:** Selecting or deriving duplicate output column names fails with `ProjectionError::DuplicateColumn`.
2. **Existing source columns:** Selecting/renaming a column that does not exist in the input schema fails with `ProjectionError::MissingColumn`.
3. **Deterministic column order:** Output schema and row values preserve the exact order of `ProjectionSpec.items` (selected/renamed columns and derived scalar columns).
4. **Purity & typing:** Derived columns require a pure typed task whose declared output `ColumnKind` matches the produced `CellValue` on every row; impure tasks fail with `ProjectionError::ImpureTask` and mismatched values fail with `ProjectionError::TypeMismatch`.

## Atomic Failure Semantics
- Input tables are borrowed immutably (`&TypedTable`) and are never modified.
- Schema validation, step-budget checks, and row derivation run into a fresh output buffer.
- Any error (missing/duplicate column, impure task, type mismatch, or step-budget exhaustion) discards the partial buffer and returns `Err(ProjectionError)`.

## Constraints
- Proposal-only design; no grammar changes and no release changes.
- Pure Rust, `#![forbid(unsafe_code)]`, no new dependencies, and no host capabilities.