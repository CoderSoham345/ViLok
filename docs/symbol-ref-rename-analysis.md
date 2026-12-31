# Read-only symbol references and rename analysis (proposal prototype)

Original design by CoderSoham345 in #297 for #278. This follow-up implements
the read-only model in `vilok::engine::symbols`; it remains a proposal
prototype, not an enabled editor/LSP feature, syntax addition or change to
runtime permissions.

## Core model and resolution

- `SymbolId` is a one-based declaration-order identifier. The checked AST may
  internally order tasks by dependencies; the index renumbers them by textual
  declaration order. IDs are stable within an unchanged checked source snapshot,
  not persisted across edits.
- `Symbol` records ID, name, kind (Variable, LoopBinding, TaskParam or Task),
  scope ID and exact declaration span. Scope IDs use ordered source traversal.
- `Reference` records a unique binding or an explicit ambiguous candidate set,
  its role (Declaration, Read, Write or Call), its scope and exact source span.
- `SourceSpan` is one-based, inclusive Unicode scalar columns and line, plus
  zero-based half-open UTF-8 offsets into the exact source. The BOM, indentation
  and CRLF are counted as part of that source, not normalized or stripped in the
  returned offsets. References are sorted by source span and role and cannot
  overlap. Comments, string contents, record/table field labels and library
  function names are not variable/task references.

This is a read-only analysis of the real checked parser AST, not an independent
lexical guess. Every AST expression and action has an explicit reference walk.
Static type inspection retains the checked source name even when the engine
computes a type result at check time. The parser also retains its exact newly
visible names at conditional/error-handler joins; analysis does not guess
which types and schemas agree.

1. **Variables and constants:** a first assignment in the enclosing scope
   declares the binding; subsequent assignments to a visible name write that
   binding. Reads in expressions resolve against the names available at that
   step. Mutations of an existing collection/record are writes.
2. **Loops:** checked `for each item in items`, `repeat each idx from 1 to 3`,
   and the compatibility form `count from 1 to 3 as idx` declare the loop item
   in the child body scope, not in the parent. Bounds and source collections
   resolve before the loop binding. ViLok refuses a loop binding named like an
   already visible name; this prototype does not invent permissive shadowing.
3. **Tasks:** a task declaration has a top-level ID and explicit call references.
   Parameters and local variables live in a fresh private task frame. They may
   use the same spelling as unrelated main/frame-local variables, but neither
   can reference the other's data. Current checker restrictions on task-name
   collisions still apply.
4. **Conditionals and try:** every arm has an independent child scope and
   inherited names. A variable introduced independently in both arms can be
   visible afterward only if the production checker joins it. Post-join
   references have both possible IDs; renaming either declaration independently
   is rejected, rather than guessing which runtime branch will be selected.
   Variables introduced in only one arm do not leak. Loops do not leak new
   local bindings. Existing outer writes retain their original ID.

## Read-only rename rules

`Index::analyze(source, Limits::default())` first checks the entire source with
the production checker. Invalid source, resource-limit exhaustion and
inconsistent AST source provenance return an error rather than a partial index.
Use `symbols()`, `references()` and `reference_at(line, column)` to inspect it.

`rename_symbol(id, new_name)` or `rename_at(line, column, new_name)` returns
ordered `RenameEdit` values containing precise original spans and replacement
text. The original source is never edited, run, read from disk, or sent
anywhere by this API. A same-name request returns an empty plan. Invalid
identifiers are rejected by the current checker identifier rules; the prototype
also conservatively disallows command heads `task`, `do`, `give` and replacements
longer than 64 UTF-8 bytes. Zero or ambiguous target definitions reject rather
than guessing. The preview is built in memory, checked, then re-indexed: each
reference role, scope, identity, and translated byte range must agree with the
original snapshot, and only the target declaration's name may change. This
also rejects capture, merging separate bindings, conflicting declarations and
contextual grammar changes. No edit plan is returned on any rejection.

Resource limits: default maximum 64 KiB source, 2,048 symbols, 8,192
references, 2,048 scopes, and 1,000,000 analysis work units; cloning scoped
bindings and ambiguous references is charged. Callers can lower limits but
cannot exceed defaults. A candidate rename is also bounded and rechecked.
The production parser retains its own existing depth and resource constraints.

## Worked checked example

The earlier proposal's loop spelling/shadowing example did not pass the current
checker. This equivalent scoped example does:

```vilok
set total to 10
set items to list of 1, 2
for each item in items
    set total to total + item
end for
show total
set result to double using total
task double using total as number
    give back total * 2
end task
```

The two `total` bindings are separate: the outer declaration (line 1, columns
5–9) is read and written on line 4, read on line 6, and passed as an argument
on line 7. The task parameter (line 8, columns 19–23) has its own ID and is
read on line 9; an outer rename never touches that parameter. The loop binding
`item` is declared on line 3 (columns 10–13) and read on line 4.
Renaming `item` to `items` is rejected because this captures a visible name,
and `show` is an invalid identifier. Renaming the outer `total` to `sum_value`
returns edits only to its four source lines, while leaving the task parameter
spelling unchanged.

A join is intentionally ambiguous:

```vilok
set ready to yes
if ready is yes
    set selected to 5
otherwise
    set selected to 7
end if
show selected
```

The last reference resolves to both branch declaration IDs. Neither branch
can be renamed independently.

## Verify and limits of scope

Run `cargo test --locked --test symbol_reference`. The integration tests call
the checked analyzer on real ViLok source and every checked example, verify
exact UTF-8/Unicode/CRLF/BOM spans, task and nested loop scopes, branch
ambiguities, labels and strings, limits, invalid/capture rejection, and apply
an edit plan to a separate test-only in-memory preview to confirm that both
scripts execute with the same output. The existing language server remains
diagnostics-only; this prototype has no LSP request, automatic edit
application, editor-side dependency, or host capability.
