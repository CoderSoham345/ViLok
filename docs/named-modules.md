# Named modules (candidate)

> Status: an opt-in candidate. Ordinary builds leave it out.

A project can already [share task files](explicit-project-composition.md), but
all of those tasks live under one set of names. With named modules, the person
running the program gives each file a name. A program then calls `goods.total`
or `shipping.total`, and the two tasks never clash.

## Decided so far

Sajid decided these points for the opt-in candidate:

1. The host, not the program, chooses the module names.
2. A program calls a module's task by its qualified name, like `goods.total`.
3. Private tasks are deferred. For now every task in a module can be called.
4. A module may use its own qualified name.

The feature stays opt-in, behind `candidate-modules`.

## Try it

The [shop order example](../examples/named-modules/main.vilok) uses three
modules. [Goods](../examples/named-modules/modules/goods.vilok) and
[shipping](../examples/named-modules/modules/shipping.vilok) both define a task
named `total`, and [receipt](../examples/named-modules/modules/receipt.vilok)
calls both. Run this from the repository root:

```sh
cargo run --locked --features candidate-modules -- run examples/named-modules/main.vilok --module goods=modules/goods.vilok --module shipping=modules/shipping.vilok --module receipt=modules/receipt.vilok
```

It prints the [expected output](../examples/named-modules/expected-output.txt),
ending with `To pay: 29`. Replace `run` with `check` or `diagnostics` to look
for mistakes without running any steps.

## Rules

- `--module name=file.vilok` names a file. Repeat it for more files. The order
  does not matter: modules are always read in alphabetical order.
- A module file holds only tasks and notes, like a `--tasks` file. The same path
  rules apply: a relative `.vilok` path inside the entry program's folder.
- Write `goods.total` wherever a task name can go: after `to` in `set`, after
  `set ... as number to`, after `do`, and after `using` in `map` and `filter`.
- Inside a module, call its own tasks by their short names or their full names.
  Inside `goods`, `total` and `goods.total` are the same task. Call another
  module's tasks by their full names.
- A module cannot see tasks in the entry program or in `--tasks` files. Those
  files still share one set of names with the entry program.
- A value can have the same name as a module, or as a task in another module.
  `goods` alone is a value; `goods.total` is always a task.
- A module name follows the ordinary name rule and has at most 64 letters. The
  library groups the build can call are taken: `csv`, `json`, `math`, `stats`,
  `text` and `units`, plus `pattern`, `uri` and `markup` when their candidate
  features are on. A build without `candidate-library` has no library groups, so
  there `math` is an ordinary name. `text` stays a reserved word everywhere.
- Inputs and return kinds are checked across modules before any step runs. A
  cycle of tasks through `set`, `do`, `map` or `filter` is refused, whichever
  names it is written with. Tasks keep private values, copied inputs and the same run limits.
- All files share one source budget. A project has at most 64 tasks, and at most
  64 task files and modules in total.

Symbol lookup and rename (`vilok::engine::symbols`) read one source and know
nothing about modules. A source that calls `goods.total` is reported as invalid
there; it gets no references and no rename edits.

A Rust host can do the same with text already in memory, using
`vilok::engine::ModuleProject`. It opens no files. Keep the `ModuleProject`
while its checked program is in use, because it owns the full task names.

## Limitations

- A program cannot name, import or look for a module. Only the host can.
- Every task in a module can be called from outside, because private tasks are
  deferred. There are no nested modules, shorter aliases or shared values.
- The browser playground still has one source box, so it cannot use modules.
- Editor highlighting and the language server do not know about qualified names.

## Run the engine tests in WebAssembly

The language tests use only text in memory, so the same file can run natively
and in WebAssembly. This needs the `wasm32-wasip1` Rust target and a WASI
runner such as [Wasmtime](https://wasmtime.dev/):

```sh
cargo test --locked --features candidate-modules --lib module_tests
CARGO_TARGET_WASM32_WASIP1_RUNNER=wasmtime cargo test --locked --features candidate-modules --target wasm32-wasip1 --lib module_tests
```
