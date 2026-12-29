# Restricted Generic Type Model for Pure Tasks (Proposal)

> **Status:** Proposal-only design document and synthetic in-memory prototype. No new grammar is reserved, and no public grammar, approved guide, or existing language behavior modifications are included.

## Scope & Non-Goals

A small, restricted parametric type model allowing reusable **pure tasks** to operate over **homogeneous collections** (e.g., `List<T> -> T`, `List<T> -> Int`, `List<T> -> List<T>`).
- **Acyclic Task Rules Preserved:** Direct and mutual recursion among generic tasks is rejected before instantiation.
- **Explicit Non-Goals:** No higher-kinded types, no trait/typeclass constraints, no subtyping/variance, no heterogeneous collections, no implicit coercion.

## Type Universe & Inference

- Base types: `Int`, `Decimal`, `Text`, `Bool`
- Type variables: explicit per-task parameter names (no shadowing, no undeclared free vars)
- Homogeneous collections: `List<Type>` (bounded nesting depth)
- First-order local unification: infers `T` strictly from concrete call-site arguments; conflicting bindings or unresolved empty lists fail with readable English diagnostics.

## Host Resource Limits & Atomic Failures

- `max_type_params`, `max_instantiations`, `max_collection_depth`, `max_steps`
- Limit exhaustion fails atomically and is marked uncatchable so `try` cannot swallow resource termination.

## Prototype Location

- `src/generic_task_prototype.rs` — isolated, dependency-free, `#![forbid(unsafe_code)]` prototype.
- `tests/generic_task_prototype.rs` — deterministic Cargo integration tests.
