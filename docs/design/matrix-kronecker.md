# Matrix Kronecker Product (Proposal #408)

## Summary
Builds on the approved rectangular `Matrix` (`#121`) with a checked Kronecker product in an isolated prototype (`src/matrix_kronecker_prototype.rs`). Each cell of the left matrix is replaced by that cell times the whole right matrix, so a 2x1 matrix and a 2x3 matrix give a 4x3 matrix. This is proposal-only: it adds no ViLok syntax and is not connected to the interpreter.

## Semantics
- **Two functions**: `kronecker_shape` checks sizes and returns the result's rows and columns. `kronecker` calls it, then builds the new matrix.
- **Row-major order**: Result cells run left to right, then top to bottom. Counting from 1, the cell from left `(r, c)` and right `(s, d)` is at row `(r - 1) * right rows + s`, column `(c - 1) * right columns + d`.
- **Order of checks**:
  1. Both matrices must have at least one row and one column.
  2. Row, column and cell counts, using checked multiplication.
  3. Output limits from `MatrixLimits`: rows, columns and cells.
  4. The work limit, `max_work`. Each result cell costs one multiplication.
  5. Only then is the result allocated.
- **Exact numbers**: Cells use `Decimal::checked_mul`. A result that is too large, too small or needs more than 18 decimal places is an error naming the row and column. Nothing is rounded.
- **Atomic failure**: Any error returns only a message, never a partial matrix. Both inputs stay unchanged.
