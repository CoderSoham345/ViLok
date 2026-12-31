# Read-Only Symbol Reference and Rename Analysis (Proposal)

Part of #278. Implementation and tests remain a separate PR under #278.

## Goal
Define a read-only, deterministic analysis model for resolving symbol references and validating safe renames without mutating source text or changing existing language semantics.

## Core Model
- **`SymbolId`:** Stable, opaque identifier assigned in deterministic pre-order traversal of declarations (for example `sym:1`, `sym:2`, ...). IDs depend only on declaration order within the checked program and never change when unrelated expressions are inspected.
- **`SymbolInfo`:** Stores `id`, `name`, `kind` (`Variable`, `LoopBinding`, `TaskParam`, `Task`), `scope_id`, and declaration `SourceSpan`.
- **`Reference`:** Stores `symbol_id`, `role` (`Declaration`, `Read`, `Write`, `Call`), and exact `SourceSpan`.
- **`SourceSpan`:** One-based inclusive `(line, start_col, end_col)` in Unicode scalar values.

## Lexical Lookup Rules
1. **Variables (`set` / `keep`):** Bind in the current enclosing scope. Re-assigning with `set` resolves to the nearest visible binding with the same name walking outward to the top-level scope.
2. **Loop bindings (`repeat each ... as item` / `count from ... to ... as idx`):** Introduce a new child scope for the loop body. Inside the loop, lookup finds the loop binding first; it goes out of scope immediately after the loop ends.
3. **Task parameters (`task name using p1 as ..., p2 as ...`):** Bind in the task's private frame scope. Parameters shadow outer names within the task body and are invisible outside it.
4. **Tasks (`task name`):** Bound in the top-level scope and resolved for `Call` references without colliding with local parameter/variable namespaces when explicitly separated by role.

## Deterministic Source-Span Order
The reference index MUST be emitted sorted lexicographically by `(line, start_col, end_col, role)`. For any single `SymbolId`, its declaration appears first whenever it precedes all uses; every reference entry is unique.

## Rename Validation and Rejection Rules
A proposed rename `(target_symbol_id, new_name)` is **read-only** (produces a diagnostic or an edit list of spans) and is **rejected** with no edits if any of the following hold:
1. **Invalid identifier:** `new_name` is empty, fails ViLok identifier character rules, or collides with a reserved keyword (for example `set`, `if`, `task`, `show`, `end`).
2. **Capture / shadowing:** In any scope where `target_symbol_id` is declared or referenced, another visible binding already has `new_name` (preventing an existing reference from being captured by the renamed binding, or vice versa).
3. **Ambiguity:** The rename target span resolves to zero symbols, multiple candidate symbols, or mixes incompatible roles (for example renaming a variable into an active task/keyword collision in the same lookup context).
4. **Immutability / scope mismatch:** Cross-scope edits outside the declaring scope's lifetime are forbidden.

## Worked Nested-Scope Example

```vilok
set total to 10
repeat each items as total
    show total
end repeat
show total
```

### Expected Reference Index (sorted by source span)
- `sym:1` (`Variable` `total`, top-level scope):
  - Declaration: line 1, col 5..=9
  - Read: line 5, col 6..=10
- `sym:2` (`LoopBinding` `total`, loop body scope):
  - Declaration: line 2, col 22..=26
  - Read: line 3, col 10..=14

### Rejected Rename Example
- Request: rename `sym:2` (loop binding `total`) to `show` -> **Rejected (InvalidIdentifier: reserved keyword)**.
- Request: rename `sym:2` (loop binding `total`) to `items` -> **Rejected (Capture: `items` is already visible in the loop scope)**.
- Request: rename `sym:1` (outer `total`) to `total` -> **No-op / unchanged**; renaming `sym:1` to `sum` succeeds safely because `sym:2` shadows only inside the loop body, producing edits solely for line 1 col 5..=9 and line 5 col 6..=10.

## Constraints
- Proposal-only design; no grammar changes, no new dependencies, and no host capabilities.
- Implementation and automated tests belong in a separate follow-up PR under **#278**.
