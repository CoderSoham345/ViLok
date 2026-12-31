# Immutable Typed Table Projection (Proposal)

Part of #273.

## Goal
Propose an immutable projection over ViLok's existing bounded `Table` (`src/table_prototype.rs`) that:
- Selects existing columns
- Renames selected columns
- Derives a scalar column via a trusted toy callback

Builds directly on `vilok::table_prototype::{Table, Column, Cell, ColumnKind, TableBudget}` and coordinates with **#105** (`src/table_query_prototype.rs`) without duplicating filter/sort logic.

## Schema Validation, Exact Numbers & Column Order
1. **Unique output names:** Selecting or deriving duplicate output column names fails with `ProjectionError::DuplicateColumn`.
2. **Existing source columns:** Selecting/renaming a column that does not exist in the input schema fails with `ProjectionError::MissingColumn`.
3. **Deterministic column order:** Output schema and row values preserve the exact order of `ProjectionSpec.items`.
4. **Exact `Number` semantics:** `Cell::Number(String)` values preserve exact decimal representation and are validated by `Table::empty` / `Table::add_row`.
5. **Trusted toy callback (not proof of purity):** The `DerivedTask` function pointer is treated strictly as a trusted toy callback for this prototype—it does **not** prove purity in the general language.

## Bounded Resource Accounting & Atomic Failure
- Input tables are borrowed immutably (`&Table`) and validated with `table.validate_for_budget(budget, &mut work)`.
- Output tables are built in a fresh `Table::empty(out_schema, budget)` buffer, inserting rows via `Table::add_rows_with_work(out_rows, spec.budget, &mut work)` so validation, projection, and output insertion share a single cumulative `work` counter so `max_rows`, `max_columns`, `max_bytes`, `max_cell_bytes`, and `max_work` are enforced on both input and output.
- Any error discards the partial output buffer and returns `Err(ProjectionError)`, leaving the input untouched.

## Constraints
- Proposal-only design; no grammar changes and no release changes.
- Pure Rust, `#![forbid(unsafe_code)]`, no new dependencies, and no host capabilities.