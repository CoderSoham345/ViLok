# Compact Internal Instruction Representation (IR) & Equivalence Harness (Proposal)

> **Status:** Proposal-only design document and synthetic in-memory prototype. No native code generation, no JIT, no permission changes, no public runtime replacement, and no public grammar or existing language behavior modifications are included.

## Scope & Supported Pure Subset

A small, flat bytecode representation (`IrProgram`) for a reviewed, pure subset of ViLok programs:
- Literals (signed `Int`, `Bool`)
- Local variable load/store
- Pure arithmetic (`Add`, `Sub`, `Mul`, `Div`) with checked arithmetic
- Pure comparison (`Lt`, `Eq`)
- Conditional jump (`JumpIfFalse`) and bounded loop jump (`Jump`)
- Explicit `Halt`

Programs outside the pure subset (I/O, filesystem, network, shell, secrets, dynamic permissions) are rejected explicitly before execution.

## Resource Limits & Atomic Failures

- `max_instructions`, `max_constants`, `max_locals` (compile/validation budgets)
- `max_steps` (execution step budget preventing infinite loops)
- `max_stack_depth` (bounded operand stack via checked preallocation)

Exceeding any limit or overflowing arithmetic fails atomically and is marked uncatchable so `try` cannot swallow resource termination.

## Prototype Location

- `src/compact_ir_prototype.rs` — isolated, dependency-free, `#![forbid(unsafe_code)]` prototype.
- `tests/compact-ir-prototype.rs` — deterministic differential equivalence tests against the reference evaluator.
