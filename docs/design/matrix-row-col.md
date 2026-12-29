# Matrix Row and Column Extraction and Replacement (Proposal #270)

## Summary
Builds on the approved rectangular `Matrix` (`#121`) with checked 1-based row/column extraction and atomic whole-row/column replacement in an isolated prototype (`src/matrix_row_col_prototype.rs`).

## Semantics
- **Typed bounded values**: Extraction returns an owned `Vec<Decimal>` bounded by the matrix's existing `MatrixLimits` (`MAX_MATRIX_ROWS`, `MAX_MATRIX_COLUMNS`).
- **No aliasing**: Extracted rows/columns are value copies; mutating the extracted vector or the source matrix never aliases or mutates the other.
- **Shape & bounds checks**:
  - Indices are 1-based (`1..=rows` for rows, `1..=columns` for columns); `0` or out-of-range indices return an error.
  - Replacement requires `values.len() == matrix.columns()` (for rows) or `values.len() == matrix.rows()` (for columns).
- **Atomic failure**: All bounds and shape checks run before any cell in `Matrix` is mutated, leaving the matrix unchanged on any error.
