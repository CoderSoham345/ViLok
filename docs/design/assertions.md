# Isolated tests and explicit expectations (#129)

**Proposal only.** No source syntax, parser, interpreter, CLI or browser behavior is enabled by this design.

Candidate grammar (each keyword is literal; quoted labels follow existing text-literal rules):

```text
test-block := "test" text-literal newline (pure-set | expectation)+ "end test"
expectation := "expect" expression "is" expression | "expect" yes-no-expression
pure-set := "set" identifier "to" expression
```

For the first slice, expressions are existing scalar Number, Text and Yes/No literals or previously set local names. Equality is exact, same-kind, case-sensitive and does not round or coerce. The short form requires a Yes/No value. Tests may appear at top level only, require a unique nonblank label and at least one expectation; nesting, task calls, input/output, file/network operations, mutation of other scopes and new permissions are not part of this slice. An expectation outside a test is rejected by this candidate design. Normal approved syntax, including existing identifiers, remains unchanged until the maintainer approves integration.

```text
set total to 10
test "shopping total"
    set total to 150
    expect total is 150
end test
test "another calculation"
    set total to 4
    expect total is 4
end test
```

Checker inspects both partitions, checking names and types without executing statements; normal run executes only normal steps. An explicit future suite runner would run test blocks in source order, each with an empty independent scope, no shared normal-run or test values (even same names can have different kinds across tests). No implicit test execution or state transfer. Empty suite yields zero outcomes, not a fabricated passing assertion. Each failed expectation stops that test and reports label, one-based statement position and a deterministic reason; remaining tests continue. Shared host work budget charges each test start and executed statement; exhaustion stops the entire suite, not a catchable assertion failure. Validation checks host limits on test count, IR nodes and cumulative literal/name bytes before execution; validation never evaluates a value. No dynamic code, callbacks, I/O or host capabilities in prototype.

The isolated Rust prototype accepts typed structured IR (not source text); tests demonstrate the candidate semantics and static checks. It does not claim source parsing or user-facing diagnostics are implemented. Future integration requires approval, parser/checker changes, existing engine budget integration, diagnostics with source spans, and native/browser parity tests.

Run proof: `cargo test --locked --test assertions_prototype`.
