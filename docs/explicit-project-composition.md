# Reuse ViLok tasks across explicitly selected files

The native CLI can check and run a project made from an entry program and
local, task-only source files. This is host-side composition: the caller
selects the files on the command line, and the checker links their task
definitions before any program steps run. No new ViLok syntax or script
filesystem access is introduced. In-source imports such as
"use tasks from" remain proposals.

## Try a multi-file program

The [monthly budget example](../examples/multi-file-budget/main.vilok) uses
two task files:

- [tasks/budget.vilok](../examples/multi-file-budget/tasks/budget.vilok)
  calculates the remaining budget and percentage spent.
- [tasks/ratio.vilok](../examples/multi-file-budget/tasks/ratio.vilok)
  provides a reusable calculation called by the first task file.

Run these commands from the repository root:

    cargo run -- check examples/multi-file-budget/main.vilok --tasks tasks/budget.vilok --tasks tasks/ratio.vilok
    cargo run -- run examples/multi-file-budget/main.vilok --tasks tasks/budget.vilok --tasks tasks/ratio.vilok

Output:

    Spent: 70
    Remaining: 30
    Used (%): 70

The example can reuse the same task files from other entry programs in that
folder. Tasks have the same typed parameters, private frames, copied inputs,
return rules, and bounded execution as in a single-file program.

## Rules and limits

- The entry program can define tasks itself. Extra task files may contain
  only complete task definitions, notes, and blank lines. The order of task
  definitions does not have to match their call order.
- Select each extra file explicitly using one --tasks flag. Paths are
  relative to the entry program's folder, not the terminal's current
  directory. Absolute paths, parent-directory components, duplicate files,
  and canonical paths that leave the project folder are refused. Only
  regular .vilok files are read. The CLI does not discover or execute other
  files automatically. This is a trusted-host input rule, not an OS
  filesystem sandbox against malicious concurrent filesystem modification.
- All selected sources share the existing host source byte budget, and
  together may define at most 64 tasks. The CLI additionally accepts at most
  64 task files. Checking happens before execution with one task namespace;
  duplicate names and prohibited recursive task calls are rejected.
- The same file flags work with diagnostics. For multi-file checker errors,
  the JSON result contains an additional file field and a local source line
  and excerpt. Terminal errors include a project line map (entry first,
  followed by task files in argument order) for the engine's line numbers.
  Single-file output and diagnostics remain unchanged.
- The browser playground still accepts one source buffer rather than
  opening project files. Hosts can compose trusted in-memory buffers with
  the shared Rust engine's check_project_with_budgets API. The engine
  neither opens files nor obtains new permissions. No browser filesystem
  access, package installation, dynamic imports, global modules,
  namespacing/member access or add-ons are implied.

An opt-in, unapproved prototype gives each file its own names; see
[named modules](named-modules.md).

Actual source-level imports, import visibility, package dependency resolution
and web project editing remain separate design decisions.