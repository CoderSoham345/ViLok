# Fixed-shape collections: approved source grammar

**Approved on December 29, 2026.** Ordinary ViLok builds accept these exact declarations; the previous feature name remains for compatibility. These examples exercise the normal source checker, runtime and terminal program, not a separate Rust demonstration. The implementation has no script switch, new dependencies, I/O permissions or list-to-array coercion.

## Try the two shapes

From the repository root:

```text
cargo run --locked -- check docs/design/fixed-collections-preview.vilok
cargo run --locked -- run docs/design/fixed-collections-preview.vilok
```

The [complete program](fixed-collections-preview.vilok) allocates five numeric scores, replaces the third, independently changes a text slot and then writes the score plus 0.25 into a matrix. Output, one value per line: `42`, `5`, `blue`, `rose`, `2`, `3`, `42.25`, `0`.

| Shape | Declare | Read and update |
| --- | --- | --- |
| Fixed array | `set scores to array of 5 numbers filled with 0` | `length of scores`, `item 3 of scores`, `replace item 3 of scores with 42` |
| Text array | `set labels to array of 2 text filled with "new"` | Same operations; replacement must be text. |
| Rectangular numeric matrix | `set grid to matrix of 2 rows and 3 columns filled with 0` | `rows of grid`, `columns of grid`, `cell 2, 3 of grid`, `set cell 2, 3 of grid to 17` |

Sizes, indices and fills accept one literal or a previously set scalar name. Both axes and array indices start at 1; decimals are accepted only when exactly integral. Use a comma followed by a space between matrix coordinates to avoid ambiguity with grouped numeric literals. A size is evaluated at creation; an array may be empty but neither matrix dimension may be zero. Replacements accept ordinary scalar expressions, including reads from the same collection. Assign a fresh name to define a collection; use indexed updates rather than redeclaring it. Ordinary lists remain resizable and keep their existing syntax.

An array uses the same existing `for each score in scores` / `end for`
collection loop as a list. Each visit produces the element in increasing
one-based position order; a zero-length array produces no visits. The item
is loop-local. The array must stay unchanged during the loop (including
nested loops). Update other arrays, or replace an entry in the source after
the loop. The loop shares the ordinary list work budget and does not create
a second collection. Matrices still require explicit row and column reads.
[Run the fixed-array report](fixed-array-iteration.vilok).

## Bounds and ownership

Matrix shape validation uses the prototype’s per-axis limits (1,024 each) and checked product, further restricted by the engine’s per-collection limit (10,000 total entries). Arrays share that 10,000-entry limit. Text arrays preflight the logical UTF-8 bytes of the fill across all slots (256 KiB per collection). Their immutable text data may share storage internally but changing a slot never changes another slot.

Fixed-shape storage and regular lists claim the same run-wide item and text allowances. Construction is charged for every slot, its text bytes and an operation before the store is populated. An interrupted construction publishes no partial result; dropping it releases live storage, but cumulative work is not refunded. Reads and updates consume shared work; an invalid position is rejected before mutation. Exhausting a host quota is not a recoverable script failure.

A whole array or matrix is not presently a passable, printable or copyable language value. Select a scalar explicitly. No mutating list commands, arbitrary nested collections, row views, broadcasting or conversions are introduced. [Matrix arithmetic](matrix-arithmetic.md) is separately approved. Tables and dictionaries are separate work.

## Verify

```text
cargo test --locked --test fixed_collections_source
cargo test --locked --no-default-features --test fixed_collections_source
cargo test --locked --no-default-features --features candidate-fixed-collections --test fixed_collections_source
```

The first command checks that the default CLI rejects both the sample’s check and run. The second runs the sample in the actual CLI plus positive, rejecting, one-based bounds, mutation, type isolation, atomicity and shared-budget tests. Release, wording and potential grammar extensions remain decisions for the maintainer.
