# Current state

Last checked on 2026-12-29 against merged main and the approved source promotion branch. Replace old facts when the project changes.

For the eight settled grammar choices and remaining prototype integration order, see [the approved table](design/core-candidates.md). These choices are recorded in [decisions](decisions.md#core-grammar). The additional fixed-shape collections, immutable nested values and separate BigDecimal kind were approved separately on December 29; [their decision](decisions.md#fixed-shapes-immutable-nested-collections-and-explicit-bigdecimal) enables them in normal builds. No release version has changed. Historical branch notes below predate the decision.

The approved pure standard-library catalog provides source-level text, JSON, CSV and exact quantity conversion, with the same Rust interpreter and shared limits in terminal and browser. See [catalog and runnable example](design/pure-library-source.md). Catalog 1.1.0 switches on eight of the 24 extension functions in every build with the pure library enabled (`math.truncate`, `math.factorial`, `math.combinations`, `math.permutations`, `stats.product`, `stats.variance`, `stats.sample_variance`, `text.reverse`). The sixteen that repeat existing wording stay behind the opt-in `candidate-library-extended` feature and wait on Sajid; see [library extension](design/library-extension.md).

Fixed heterogeneous tuples are approved source: checked shape, scalar projection, atomic unpack and task returns. The original isolated prototype remains tested.

## Shared work

Use the [ViLok board](https://github.com/users/sazid63/projects/2/views/1) and linked issues for current assignments and handoffs. Follow [CONTRIBUTING.md](../CONTRIBUTING.md) and [AGENTS.md](../AGENTS.md). The latest issue comment and pull request track ongoing work.

## Working now

- ViLok is a terminal preview written in Rust. The source and project harness are on GitHub. The approved 0.3 language rules are implemented: lowercase snake_case names and reserved words, `note` lines, signed checked `+`, `-` and `*` with brackets, text joining with `with`, and comparison words with `and`/`or`. The package version in `Cargo.toml` and editor metadata stays 0.2.0 until Sajid approves a release number.
- Programs store text and exact numbers, do checked `+`, `-`, `*` and `/`, round exact results with `round ... to ... places`, join values with `with`, show results, ask questions, compare with words, combine checks with `and` or `or`, and repeat steps. A line starting with `note` is skipped.
- The checker examines all paths before a program runs, keeps each name to one kind, and asks for brackets when signs mix. Wrong number answers get another try. The runner stops on overflow, a negative repeat count or closed input. Inside `try`, overflow and other data failures run the `otherwise` steps instead; closed input still stops the run.
- See [the current guide](guide.md), [the quiz](../examples/quiz.vilok), [the shopping total](../examples/shopping.vilok) and [the discount example](../examples/discount.vilok). These examples run. The older Claude draft covers more features.
- The [playground](../playground/README.md) runs the same Rust interpreter as WebAssembly in a worker. Enter answers in **Input lines** before pressing Run. The browser caps output at 256 KiB. Lessons, examples, AI prompt, tokenization, auto-indent, and browser editor and worker logic live in Rust (`src/web/` and `web-ui/`). Generated JavaScript bindings and tiny initialization bootstraps are build output only; no hand-written JavaScript application source is tracked.
- The [website](../website/README.md) and playground build/test/serve tooling is written in Rust (`cargo run --bin vilok-web -- ...`) with no Node.js requirement. The [installation guide](installation.md) covers Windows and Unix packaging. The [experimental editor extension](../editors/vscode/README.md) includes highlighting and 12 snippets. A merged build does not establish that a release or live site has been published.
- The Rust suite includes engine, CLI, diagnostics, examples, web, host budget and simulated permission-policy tests. GitHub Actions checks Rust on Windows, macOS and Linux. Run the [browser checks](../CONTRIBUTING.md#browser-checks) separately.
- [specification.md](specification.md) describes exactly what the 0.3 rules do. Proposals for the rest of the language are in [design/](design/README.md).
- Scripts cannot access files, websites, secrets or the shell. Only the runner reads the program selected by the user.

- The merged host budget layer bounds source, one answer, all answers and output. A host limit for joined text values stops `with` from growing one value without bound. Exact decimals are connected to source syntax for literals, arithmetic, division, number input and `round`. The first bounded-list slice is now connected to the normal interpreter: comma-separated literals, length, one-based indexing, append, indexed removal and indexed replacement. The source path uses the existing shared list accounting; see the [bounded-lists RFC](design/bounded-lists.md). An isolated default-deny permission model remains a simulation; PR #41 adds an isolated [read-only capability proof](design/read-only-capability-proof.md) with reference-protocol tests and Linux-only native experiments. Real file commands remain disabled, and the public interpreter is not sandboxed for filesystem access. The experimental structured-failure core (`src/failure.rs`) and its RFC still do not change the parser or runner. See the [threat model](design/threat-model.md) and [security testing notes](security-testing.md).

- PRs #52–#58 integrated records, list iteration, typed bindings, boolean values, numeric helpers, repeat expressions and tasks into the shared interpreter. The approved subset is recorded in [the core decision](decisions.md#core-grammar). General boolean expressions and collection kinds, additional type declarations, and the other numeric helpers remain proposals.
- The review branch adds the four approved numeric statistics and a combined core grammar script. The new commands are implemented in the checked shared interpreter, not merely Rust prototypes.
- Text operations are approved for a first slice (2026-12-26): `length of` text,
  `contains`, `starts with`, `ends with`, `uppercase of` and `lowercase of`.
  A second slice adds `trimmed`, `replace every`, `split ... at`, `joined by`
  and the `letter` forms. Both are in the guide and the specification; see
  [text-operations.md](design/text-operations.md).
- `try` ... `otherwise` ... `end try` is approved (question 11, 2026-12-26) and
  merged from PR #60. A data failure inside `try` runs the `otherwise` steps;
  resource limits always stop the run. It is in the guide and the
  specification. See [decisions.md](decisions.md#handling-a-failure-with-try).

- PR #52 integrated fixed-schema records; the construction, read and update slice is now approved. Remaining record features are described in [bounded-records.md](design/bounded-records.md).
- A parser-free, dependency-free static semantic checker prototype is on
  `work/static-semantic-checker`. It checks an in-memory typed representation
  only; its scope, type, result and recursion rules remain proposals. See
  [static-semantic-checker.md](design/static-semantic-checker.md).

- Fixed array/matrix, immutable nested and BigDecimal source paths are approved; ordinary builds now enable them together. All three remain bounded and the previous Cargo feature names still work for explicit legacy opt-out. The typed dictionary source is also approved and enabled in normal builds. Typed table source is now integrated and approved in default builds; the contributor prototype is reused, with checked scalar cells, schemas, row mutation and shared resources. CSV and query integration remain separate. Ordered scalar sets are also approved default source. FIFO and priority queues and the four matrix arithmetic forms are now approved in ordinary builds.

## Waiting on Sajid

- Additional list-derived operations, collection task signatures, optional values, record schemas and modules remain proposals beyond the eight approved rows.
- Membership and `otherwise if` are executable but remain unapproved. Conditional repetition, numeric ranges and nearest-loop control are approved.
- Candidate type inspection (`type of value`) and static type checks (`is a
  number`, `is text`, `is a boolean/list/record`) are now implemented and
  tested, but remain proposals. Their decisions and limitations are in
  [type-inspection.md](design/type-inspection.md).
- Candidate task/procedure failures now include call names along the path while
  retaining the failing source line and catchability classification.

- The remaining version 1 wording, including site and secret permissions, file types and windows. The original [command draft](https://claude.ai/artifact/8jsLoR9ZGT3yhFmfWFFcMq) and four proposed programs are separate from this preview. The original draft files were stored in the Claude project under vilok-v1.
- Whether the file type check should be `if kind of photo is "picture"`.
- Whether general boolean literal and expression rules beyond the approved yes/no conditional and filter forms, bare checks such as `if ready`, or boolean list/record values become stable. The draft implementation is documented in
  [data-model.md](design/data-model.md#yesno-values-and-expressions-open-proposal).
- Whether additional scalar type annotations beyond the approved forms, or collection and record annotations, should become stable.
- Explicit empty-list construction remains undecided, as do language questions 11 and 13 to 15 in [decisions-needed.md](design/decisions-needed.md). Questions 1 to 7 are built as 0.3. Questions 8, 9, 10's initial list slice and 12 are decided in [decisions.md](decisions.md).
- Whether to bump the package version from 0.2.0 to 0.3 and publish a release.

## Work outside main

Check [open PRs](https://github.com/sazid63/ViLok/pulls) and the latest session handoff before starting overlapping work. The previously reported starter-kit, diagnostics, website and playground branches are merged. Website and playground QA is part of main; check open PRs before editing those areas.

## Next

- Review the yes/no syntax and semantics in [data-model.md](design/data-model.md#yesno-values-and-expressions-open-proposal) before treating it as stable.
- Measure the [input budget test profile](design/input-limits.md) before choosing runner defaults. No fixed language-wide input size was adopted.
- Before release, verify that the [license text](../LICENSE) and Cargo metadata are included in release packages. Follow the [release checklist](release-checklist.md).
- Try the quiz and shopping program with first-time users. Check whether they can change the question and fix a mistake using the error message.
- Build and test the [five file permissions](design/permission-language.md) from question 12 before enabling file commands. Internet access also needs separate checks. Simple windows are still planned.

## Current limits

The number range, lowercase name rules, list caps, depth of 32 blocks and 32 brackets, and one million steps are current implementation limits. The eight approved core choices and the three subsequently approved fixed/nested/BigDecimal forms run through the shared interpreter; unrelated candidates remain provisional. File commands and windows remain disabled.

## Language feature status

| Feature | Syntax | Normal interpreter | Native/WASM | PR |
| --- | --- | --- | --- | --- |
| Bounded lists: literal, length, read, append, remove, replace | `list of`, `length of`, `item N of`, `add`, `remove item N`, `replace item N` | Implemented | Shared Rust engine; native and WASM | [sazid63/ViLok#51](https://github.com/sazid63/ViLok/pull/51) |
| Bounded records | Approved: `set product to record`, `field of product`, `set field of product to value` | Integrated fixed fields; spelling approved Dec 29 | Shared Rust engine; native and WASM builds pass | [sazid63/ViLok#52](https://github.com/sazid63/ViLok/pull/52) |
| List iteration | Approved: `for each name in list`, `end for` | Implemented in shared interpreter; syntax and stable-input rules approved Dec 29 | Shared Rust engine; native tests and WASM/browser builds pass | [Draft PR #4](https://github.com/guide1212-blip/ViLok/pull/4), stacked on record PR #3 |
| Yes/no values and expressions | Proposal: `yes`/`no`, `not`, `and`, `or` | Implemented on draft branch; literal spelling, bare checks and container scope remain open | Shared Rust engine; native/WASM validation passes | [Draft PR #6](https://github.com/guide1212-blip/ViLok/pull/6), stacked on PR #4 |
| Explicit scalar types | Approved: `set price as number to 2.50`, `keep label as text to "ok"` | Implemented; further annotations remain provisional | Shared Rust engine; native/WASM validation passes | [Draft PR #7](https://github.com/guide1212-blip/ViLok/pull/7) |
| Numeric operations | Proposal: `remainder of`, `absolute value of`, `smaller/larger of`, `number/text from` | Implemented on draft branch; wording and edge cases need review | Shared Rust decimal core; native/WASM validation passes | [Draft PR #8](https://github.com/guide1212-blip/ViLok/pull/8) |
| Repeat-count expressions | Proposal: `repeat numeric_expression times` | Implemented on draft branch; extension needs review | Shared Rust engine; native/WASM validation passes | [Draft PR #9](https://github.com/guide1212-blip/ViLok/pull/9) |
| Bounded tasks and returns | Approved: typed scalar inputs, `give back`, and `set result to task using inputs` | Typed calls and private frames approved; future signatures not settled | Shared Rust engine; native/WASM validation passes | [Draft PR #10](https://github.com/guide1212-blip/ViLok/pull/10) |
| Structured failures | `try`, `otherwise`, `end try` (approved) | Implemented | Shared Rust engine; native and WASM | [sazid63/ViLok#60](https://github.com/sazid63/ViLok/pull/60) |
| Text operations, first slice | `length of` text, `contains`, `starts with`, `ends with`, `uppercase of`, `lowercase of` (approved) | Implemented | Shared Rust engine; native and WASM | Draft PR from `work/text-operations` |
| Text operations, second slice | `trimmed`, `replace every ... with ... in`, `split ... at`, `joined by`, `letter N of`, `letters N through M of` (approved) | Implemented | Shared Rust engine; native and WASM | Draft PR from `work/text-operations-2`, stacked on the first slice |
| `otherwise if` chains | `otherwise if <check>` between `if` and `otherwise` | Candidate in this work; not approved | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| Repeat-until loops | `repeat until <check>` ... `end repeat` | Approved Dec 29 | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| Inclusive numeric ranges | `is between 50 and 100`, `is not between 50 and 100` | Candidate in this work; not approved | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| Empty text checks | `is empty`, `is not empty` | Candidate in this work; not approved | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| Count ranges | `count from 1 to 10 as place`, `count from 10 to 1 by 2 as place` | Retained for compatibility; `repeat each` is canonical | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| Loop-control aliases | `stop repeating`, `skip this item` | Accepted compatibility aliases; teach `break` and `continue` | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| List insertion and clearing | `insert 15 at position 2 of numbers`, `clear numbers`, `numbers contains 20` | Candidate list operations; not approved | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| First and last text letters | `first letter of message`, `last letter of message` | Candidate Unicode character access; not approved | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| Text search | `position of text in message`, `count text in message` | Candidate; positions count Unicode scalar values; matches are non-overlapping; empty search text errors | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| Caught error text | `show error message` inside `otherwise` | Candidate in this work; not approved | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| User-defined failures | `fail with "message"` | Candidate data failure; `try` may catch it; not approved | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| Numeric helpers | powers, square roots, percentage, round up/down | Candidate in this work; not approved | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| Text repeat/removal/extraction | repeated text, remove, before and after | Candidate in this work; not approved | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| Record structural equality | `first is second` for fixed records | Candidate in this work; not approved | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| List map/filter | `map list using task`, `filter list using boolean_task` (empty results retain element kind) | Approved Dec 29 | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| List endpoints | `first item of list`, `last item of list` | Candidate in this work; empty-list reads report an error | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| Record copy/fields/clear | `copy of record`, `fields of record`, `clear record` | Candidate in this work; not approved | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| Type inspection and checks | `type of value`, `is a number/text/boolean/list/record` | Candidate in this work; not approved; kinds are static | Shared Rust engine; native and WASM | Autonomous roadmap branch |
| Explicit conversions | `number from text`, `text from number/boolean`, candidate `boolean from text` | Candidate; boolean conversion accepts exact lowercase `yes` or `no` | Shared Rust engine; native and WASM | Autonomous roadmap branch |
