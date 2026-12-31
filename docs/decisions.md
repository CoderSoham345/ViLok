# Decisions

## How to use this file

- Read this file before any design or build work.
- Only Sajid settles an open question. Do not record a suggestion or an assumption as a decision.
- When Sajid makes a decision, add it under "Decided" using the entry template, and remove or narrow the matching open question.
- If Sajid changes a decision, add a new entry that says which earlier one it replaces.

## Decided

Sajid made the original 20 decisions on 2026-12-25. The write-up is at https://claude.ai/artifact/WsA1VVN2fan8WhqcLJUar9

### What it is for

- **Who writes it:** AI and beginners, equally. Every feature must be easy to read and easy to type.
- **What people build first:** scripts that automate chores and desktop apps with windows. Web apps and games are not included for now.
- **Version 1 scope:** scripts plus very simple windows with text, input boxes and buttons.
- **Main reason to pick ViLok over AI-written Python:** "You can read what AI wrote". Clarity wins, so a powerful but hard-to-read feature stays out.

### How the language looks

- **Wording:** the grammar is strict, with one exact way to say each thing. Errors suggest the right wording.
- **Blocks:** they end with closing words (`end if`, `end for`), not with spacing alone or curly brackets.
- **Storing values:** `set price to 20`, changed with `set price to price + 5`. Lines start with a verb, and `is` only checks.
- **Text and numbers:** a program says what it expects (`ask for a number`), ViLok asks again on bad input, and mixing text and numbers is an error.
- **When a step fails mid-run:** ViLok stops and explains in plain English what failed, what was already done and how to fix it. A program can opt in to skipping failures.

### How it keeps people safe

- **What "secure" means:** a program lists the files, sites and secrets it needs in plain English, and ViLok blocks everything else.
- **Permission prompts:** one approval screen before the first run, plus a second check before risky steps (deleting, overwriting, sending files out).
- **Many risky steps in one run:** ViLok asks each time, and the person can answer yes, no, or yes to all for this run.
- **Broad permissions:** "everywhere" is allowed, but with a loud red warning, and the person must type yes.
- **Who can add add-ons:** other people's add-ons are allowed only from a small list that Sajid has reviewed and approved.
- **What add-ons are written in:** only ViLok, so the same permission checks apply to them.

### How it works

- **Engine:** ViLok has its own engine (an interpreter, the program that reads and runs ViLok code), shipped as one download for Windows, macOS and Linux. Every file or internet request goes through its permission check.
- **Engine language:** Rust. ViLok stays its own language and users never see Rust.
- **Running programs in version 1:** from the terminal with any editor (`vilok run tidy.vilok` was the example). The optional [editor extension](../editors/vscode/README.md) and [browser playground](../playground/README.md) are also available in the repository.
- **Teaching AI:** AI learns ViLok from a one-page guide plus a check command it can run to find and fix its own mistakes. The language must stay small enough for one page.
- **Licence:** GPL. Others can reuse ViLok, but anyone who gives out a changed version must share its code.

### Sketch program (not final wording)

This sketch shows the decisions together. **The exact wording is not final**, so do not treat it as the specification.

```text
allow reading files in "Downloads"
allow moving files to "Pictures"

set moved to 0
for each file in "Downloads"
    if the file is a picture
        move the file to "Pictures"
        set moved to moved + 1
    end if
end for
show moved
```

### Start with the confirmed set commands

- Date: 2026-12-26
- Decision: Sajid approved building the confirmed subset now, starting with `set price to 20` and `set price to price + 5`.
- Why: These examples already have agreed wording.
- What was ruled out: Treating the rest of the draft as approved. The first build's limits on numbers and names are temporary.

### Interactive scripts, choices and repeats

- Date: 2026-12-26
- Decision: Sajid approved `show "Hello"`, `ask for text as name`, `ask for a number as age`, `if age is 18` with `otherwise` and `end if`, and `repeat 3 times` with `end repeat`.
- Why: Programs should read like plain English and be easy to pick up.
- What was ruled out: No decision was made on the other draft commands.

### Wording for ViLok 0.3

- Date: 2026-12-26
- Decision: Sajid approved the recommended answers to questions 1 to 7 in [decisions-needed.md](design/decisions-needed.md), as detailed in [build-0.3.md](design/build-0.3.md):
  1. Comparisons use words: `is not`, `is more than`, `is less than`, `is at least` and `is at most`. The ordering words work on numbers only.
  2. A condition joins full comparisons with `and` or with `or`, never both in one `if`.
  3. Maths uses `-` and `*` next to `+`. A line with different signs needs brackets, like `price + (price * tax)`. `/` waits for decimals.
  4. `-3` (minus touching the number) is a negative number. `ask for a number` accepts negatives.
  5. Names are lowercase letters with `_` only between letters, like `add_tax`. Command and joining words are reserved. `a` stays usable as a name.
  6. `with` joins values into text with one space, in `show` and `set`: `show "Total:" with total`.
  7. A line starting with `note` is a note that ViLok skips.
- Why: These are small wording choices with no new dependencies, and they unblock most beginner programs.
- What was ruled out: Symbol comparisons (`>`, `==`), mixing `and` with `or`, normal maths order without brackets, word maths (`minus`, `times`), `+` on text, `#` for notes, and capital letters in names.

### Input size policy

- Date: 2026-12-26
- Decision: Sajid declined fixed language-wide input limits. The [input design](design/input-limits.md) separates program size from host resources. The runner can set adjustable budgets for source, one answer and all answers. Stop on excess without truncation. Default values still need measurements.
- Why: A larger project should be able to move to a more capable host without rewriting its code.
- What was ruled out: A permanent 1 MiB program ceiling, silent truncation and allowing a script to override the host.

### Decimal arithmetic

- Date: 2026-12-26
- Decision: Sajid delegated questions 8 and 9. For a release after 0.3, use one number type with exact base-ten literals, addition, subtraction and multiplication within its supported range. Use `/` for division. Round quotients to at most ten decimal places by default. Use `round x to 2 places` for explicit rounding. Ties go away from zero in both operations. Division by zero stops before assigning the result.
- Why: This gives predictable money calculations and a useful answer to `7 / 2`. See [examples and trade-offs](design/arithmetic.md).
- What was ruled out: Silent whole-number division, binary floating point for money and adding decimal dependencies to 0.3. Storage choices and display formatting remain open.

### Bounded list source syntax

- Date: 2026-12-26
- Decision: Use comma-separated literals (`set fruits to list of "apple", "banana"`), `length of fruits`, one-based `item 1 of fruits`, `add "orange" to fruits`, `remove item 2 from fruits`, and `replace item 1 of fruits with "pear"`. Lists hold one kind of scalar value, cannot contain other lists, preserve insertion order and allow duplicates. An invalid index reports an error; it never wraps. A list variable cannot be copied to another name.
- Why: This exposes the existing bounded list foundation through ordinary source while keeping indexing consistent and list updates predictable.
- What was ruled out: The earlier `an empty list` / `count of` / remove-by-value wording is not part of this slice. At that date, empty-list construction, insertion, iteration, list equality and mutable aliasing remained undecided. Iteration was approved in the 2026-12-29 core decision; the remaining choices are separate.

### File access

- Date: 2026-12-26
- Decision: Sajid delegated question 12. Adopt separate reading, creating, changing, moving and deleting grants. The first implementation will use per-run approval. Default to home subfolders and let the user explicitly choose another root. Enforce each grant on actual targets, including both ends of moves. Keep the existing separate warning for `everywhere`. Require trusted confirmation for risky actions and refuse those actions when unattended.
- Why: Moving and deleting have different consequences. Users can work on external drives without giving scripts access to unrelated folders.
- What was ruled out: Merging moves and deletes into “removing”, silent overwrites and approval through scripted input. [The permission flow](design/permission-language.md) must be tested before file commands are enabled.

### Handling a failure with try

- Date: 2026-12-26
- Decision: Sajid merged [PR #60](https://github.com/sazid63/ViLok/pull/60) and chose to record its `try` ... `otherwise` ... `end try` block as approved, answering question 11. `otherwise` is required and both blocks need a step. A data failure (dividing by zero, a missing or invalid item number, a result out of range, text that is not a number, a bad repeat count) skips the rest of the `try` steps and runs the `otherwise` steps once. Resource limits (steps, output, answers, joined text, memory, list, record and task limits, and the 64-byte limit on `number from` text), a closed answer box and failed writes always stop the run. A caught failure shows no message of its own. `try` is a reserved word.
- Why: It gives programs the decided way to opt in to skipping failures, with no silent failures and no way past a host limit.
- What was ruled out: The `... or skip` suffix, a `try` without `otherwise`, and catching check-time mistakes or resource limits. A name holding the failure reason (such as `problem`) and retrying are not part of this decision.

### Text operations, first slice

- Date: 2026-12-26
- Decision: Sajid approved the proposed wording for `length of` (text), `contains`, `starts with`, `ends with`, `uppercase of` and `lowercase of`, subject to a grammar check. The check found no clash. Matching is exact; `length of` counts Unicode characters; case changes use Rust's standard Unicode rules and stop at the joined-text budget. `contains`, `starts`, `ends`, `uppercase` and `lowercase` are reserved. See [text-operations.md](design/text-operations.md).
- Why: Chore scripts mostly work with names and typed answers, and text had no operations of its own.
- What was ruled out: Case-insensitive variants of the checks (use `lowercase of` on both sides) and counting bytes. Trimming, replacing, splitting, joining and substrings were approved later as the second slice.

### Text operations, second slice

- Date: 2026-12-26
- Decision: Sajid answered "yes" to building the second slice proposed in [text-operations.md](design/text-operations.md#second-slice-approved-and-built): `trimmed name`, `replace every old with new in name`, `split name at separator`, `split name at spaces`, `list joined by separator`, `letter N of name` and `letters N through M of name`. Text equality stays the exact `is` and `is not`, with no Unicode normalisation. Out-of-range positions, a split with no words and an empty search are failures `try` can catch; budget and list-cap stops are not. `trimmed`, `every`, `split`, `spaces`, `joined`, `letter`, `letters` and `through` are reserved.
- Why: Chore scripts need to clean up and take apart typed answers and names.
- What was ruled out: `first N letters of` and `last N letters of`. Reserving `first` and `last` broke an existing program in the test suite, and his request said to keep existing behaviour, so `letters 1 through N` covers that case instead. Also ruled out: `words of`, `join ... with` and `letters 2 to 4`, which clash with existing grammar.

### Project license

- Date: 2026-12-26
- Decision: The repository owner recorded `GPL-3.0-or-later` for ViLok in [issue #8](https://github.com/sazid63/ViLok/issues/8#issuecomment-8074646840). Programs written in ViLok belong to their authors.
- Why: This settles the version of the original GPL choice and distinguishes ViLok from the programs people create with it.
- Implementation: The [license text](../LICENSE) and Cargo package metadata record this choice. Verify that release packages carry the license before distribution.

### Core grammar

- Date: 2026-12-29
- Decision: Sajid explicitly approved all eight rows in the [original core grammar decision table](https://github.com/sazid63/ViLok/blob/878c5a42f261d1f5f410a432526a4aee6caa4217/docs/design/core-candidates.md):
  1. Typed tasks and procedures: `task double using amount as number` ... `give back amount * 2` ... `end task`; `set price to double using 3`; no-result `do reset_total`. Private frames; check arguments before execution; no recursive or cyclic calls and no mutable references.
  2. Typed bindings: `set price as number to 2.50` and immutable `keep label as text to "ok"`. Retain inference for ordinary `set`; annotations check, never convert. One public number kind, with existing rounding.
  3. Fixed records: `set item_info to record` ... `price: 2.50` ... `end record`; `price of item_info`; `set price of item_info to 3`. Named fields retain their kinds; dictionaries are separate. Contextual statistics names remain usable as record fields.
  4. Collection iteration: `for each score in scores` ... `end for`; loop-local item, stable input; `break` and `continue` affect the nearest loop.
  5. Numeric iteration: `repeat each place from 1 to 3` ... `end repeat`. Closed whole endpoints; `down to` descends and optional `by` sets a positive whole step. Existing `count from ... as ...` / `end count` syntax remains accepted for compatibility, not a second recommended spelling.
  6. Conditional repetition: `repeat while ready is yes` checks before the body; `repeat until ready is yes` checks after it. Existing `repeat N times` stays.
  7. List processing: `map scores using double`, `filter scores using passing`, `items 2 through 4 of scores`; preserve order, one-based positions and element kinds including empty output. A mapper returns the same element kind; a filter returns yes/no.
  8. Numeric statistics: `median of scores`, `percentile 90 of scores`, `spread of scores`, `modes of scores`. Nearest-rank percentiles, spread is maximum minus minimum, all tied modes in numeric order; no new globally reserved names. See [numeric statistics](stats-library.md).
- Why: These choices compose into readable, typed scripts using the existing shared interpreter and bounded resource accounting.
- What was ruled out: Implicit conversion, mutable aliases, recursion, first-class iterators, nested lists, arbitrary-precision migration, new general yes/no expression rules and generic signatures are not authorized by this decision. Other unapproved syntax remains provisional. No change to release version or host permissions.

### Fixed shapes, immutable nested collections and explicit BigDecimal

- Date: 2026-12-29
- Decision: Sajid approved the three implemented source forms for ordinary builds, replacing their earlier opt-in-only status: fixed numeric/text arrays and rectangular numeric matrices, immutable typed nested scalar collections, and a separate exact high-precision BigDecimal kind. The exact wording and current limits are in [fixed collections](design/fixed-collections-preview.md), [nested values](design/nested-values-preview.md) and [BigDecimal](design/big-decimal.md).
- Examples: `set cells to array of 2 numbers filled with 0`; `set grid to matrix of 2 rows and 3 columns filled with 0`; `set cell 2, 3 of grid to 4`; `set data to nested numbers depth 2 from ((1, 2.5), (), (7))`; `show leaf at 1, 2 of data`; `set amount to big decimal "1.000000000000000000001"`; `divide amount by divisor to 40 decimal places`.
- Why: These were validated through the actual parser, shared interpreter, CLI and playground. They remain bounded pure local values and do not enable host I/O. The separate BigDecimal kind explicitly replaces the earlier one-public-number-kind restriction in the core grammar decision; ordinary Number keeps exactly its existing range, arithmetic and division/rounding behavior. Mixing them is a check-time error; conversions are explicit through text.
- Compatibility: The existing Cargo feature names remain valid and are enabled by default. A deliberate host build with `--no-default-features` opts out; a ViLok script cannot change build features. Existing approved list grammar, one-based indexing, exact scalar kinds and immutable boundaries stay unchanged.
- What was ruled out: Implicit Number widening, unrestricted precision, mutable nested values or collection aliases, BigDecimal collection fields or task signatures, implicit array/list conversions, matrix arithmetic, dictionary/table integrations, and new permission grants are not part of this approval. No release version change was approved.

### Typed dictionary values

- Date: 2026-12-29
- Decision: Sajid approved the exact typed dictionary grammar and default integration: `set prices to an empty dictionary of number`; `set key "coffee" of prices to 250`; `set price to value of key "coffee" in prices`; `remove key "coffee" from prices`; `set names to keys of prices`; `set count to number of keys in prices`. Text, ordinary exact Number and boolean values use separate homogeneous dictionary kinds. Text keys are exact and case-sensitive (no implicit Unicode normalization), including empty keys. Duplicate keys update in place; deletion and reinsertion change position. Missing key reads and removals are recoverable data errors; resource exhaustion is never recoverable. The key list is an independent, insertion-ordered snapshot.
- Compatibility: Default builds enable `candidate-dictionaries`, preserving that feature name and explicit `--no-default-features` opt-out. No whole-dictionary equality, aliasing, nested values, task parameters, implicit BigDecimal values, external permissions or release change. See [dictionary design](design/bounded-dictionaries.md).

### Typed in-memory tables

- Date: 2026-12-29
- Decision: Sajid approved the fixed-schema table source grammar: `set expenses to table` followed by `column item as text`, `column amount as number`, `column paid as boolean`, and `end table`; `add row "Coffee", 250, yes to expenses`; `show cell amount of row 1 of expenses`; `set total to cell amount of row 1 of expenses`; `set cell amount of row 1 of expenses to 275`; `remove row 1 from expenses`; `show rows of expenses`. Rows are ordered, one-based, and newly created tables have no rows. Fixed schemas must be nonempty, uniquely named and scalar-typed. Numeric cells use existing exact Number; boolean maps to the prototype's Flag. Read values are independent scalars. Invalid row positions are recoverable data errors; shared resource exhaustion is not.
- Compatibility: Normal builds enable `candidate-tables`; `--no-default-features` explicitly opts out. Uses the contributor model and shared resource budget; no table aliases/equality, CSV, filtering, joins, grouping, sorting, nested values, task table inputs or host permissions. [Source design and runnable ledger](design/table-source.md).

### Exact matrix arithmetic

- Date: 2026-12-29
- Decision: Sajid approved `set rotated to transpose of grid`, `set totals to left matrix added to right matrix`, `set scaled to grid matrix scaled by 2`, and `set product to left matrix multiplied by right matrix`. Each operation produces an independent fixed numeric matrix and takes declared matrix operands and an ordinary Number literal/name for scaling. Addition requires equal shapes; multiplication requires compatible inner dimensions. Arithmetic preserves existing checked exact Decimal semantics, including intermediate overflow. Shared storage and work limits are fatal; shape mismatch and numeric overflow are recoverable data errors.
- Compatibility: The existing fixed-collections feature enables these statements in default builds and disables them with explicit legacy opt-out. No new dependencies, permissions, aliases, broadcasting, implicit conversion or release bump. [Matrix arithmetic design and runnable example](design/matrix-arithmetic.md).

### Fixed heterogeneous tuples

- Date: 2026-12-29
- Decision: Sajid approved `set dimensions to tuple of 12, 8, "cm"`, `show position 2 of dimensions`, `set width, height, unit from dimensions`, and `give back tuple of amount, "kg"`. Two to eight scalar fields, fixed ordered shape, one-based literal access, 1,024 summed UTF-8 bytes. Every return path of a tuple task uses the same shape. Unpack assigns distinct existing mutable scalar slots atomically after validation; stored values are immutable.
- Compatibility: Default `candidate-tuples` feature; explicit legacy opt-out, no implicit conversion, nested fields or mutable aliases. No host permissions. [Design and example](design/bounded-tuples.md).

### Scalar ordered sets

- Date: 2026-12-29
- Decision: Sajid approved `set visited to an empty set of text`, `add "Dhaka" to visited`, `remove "Dhaka" from visited`, `show size of visited`, `show visited` and `if "Dhaka" is in visited`. Choose one scalar kind: text, ordinary exact Number or boolean. Preserve exact UTF-8 identity and insertion order. Duplicate insertion and missing removal are no-ops. Shared collection bounds and work accounting apply; resource failures are fatal. No whole-set aliasing, nesting or algebra. Normal builds enable `candidate-sets`; explicit legacy opt-out remains. [Source design](sets.md).

### FIFO and priority queues

- Date: 2026-12-29
- Decision: Sajid approved `set pending to an empty queue of text`, `enqueue "first" into pending`, `set next to dequeue from pending`, and the separate priority form `set jobs to an empty priority queue of text`, `enqueue "cover" into jobs with priority 3`. Homogeneous scalar kinds (text, ordinary Number or boolean), FIFO insertion order, higher priority first with stable arrival-time ties. Priorities are exact ordinary Numbers. Dequeue requires a fresh scalar target; an empty queue is a recoverable data failure. Shared storage/work exhaustion is not recoverable. No host I/O, concurrency, mutable aliases or automatic task execution.
- Compatibility: normal builds enable `candidate-queues` and retain explicit legacy opt-out. [Queue design](design/bounded-queues.md).

## Open questions

- Additional list-derived operations and task collection signatures not covered by the core decision remain proposals, as do optional values, list-of-record kinds and modules.
- Collection membership (`value is in collection`) is implemented but still awaits approval.
- The full list of commands in version 1. A draft exists and is waiting for Sajid's approval: https://claude.ai/artifact/8jsLoR9ZGT3yhFmfWFFcMq
- The remaining permission details include saved grants, deletion recovery, websites and secrets.
- How a program describes a window and its buttons. A draft exists and is waiting for Sajid's approval.
- The remaining explicit empty-list choices and questions 13–15 in [decisions needed](design/decisions-needed.md) are unresolved.
- Dynamic records, record schema declarations, equality, and other record operations beyond the approved fixed-record slice remain proposals.
- Task features outside the approved slice, including generic signatures, named inputs and further collection inputs/outputs, remain proposals. The experimental Rust call-frame API and [static semantic checker](design/static-semantic-checker.md) are not approved language decisions.

## Weak spots to watch

These are Claude's observations, not Sajid's decisions.

- **The terminal may put off beginners.** Sajid wants anyone to pick ViLok up, but version 1 starts in a terminal. It needs a very gentle getting-started guide.
- **Broad access weakens the safety promise.** People may type yes without thinking. The warning should name what could go wrong, not just ask "are you sure".
- **Reviewing add-ons takes Sajid's time.** Every update needs checking too, not just the first version.
- **The GPL could worry users.** The README should say clearly that programs people write in ViLok belong to them.

## Entry template

```markdown
### Short title of the decision

- Date: YYYY-MM-DD
- Decision:
- Why:
- What was ruled out:
```
 
## Pure standard-library calls, typed conversion and quantities

- Date: 2026-12-29
- Decision: Sajid approved all four pure library designs with the single
  literal qualified call form `set result to library text.find using source, needle`
  (or `show library ... using ...`); exact checked positional inputs, a closed
  built-in catalog 1.0.0, no runtime registration or host access. New calls are
  complete set/show expressions. Existing names and user-task syntax are
  preserved; no new global reserved words.
- Text: exact Unicode scalar search and inclusive slice, prefix/suffix,
  contains, trim, length, literal wildcard matching with the approved escape
  convention, and line splitting/joining with CRLF-to-LF normalization only.
- JSON: explicitly typed scalar, homogeneous list/dictionary, and nested list
  parse/format operations; ordinary exact Number, sorted object keys, null,
  duplicate keys, incompatible shapes and malformed input rejected.
- CSV: required checked header, exact scalar types, quoted in-memory text;
  parse copies the schema of a named table into a fresh independent result.
- Units: distinct immutable quantity kind, explicitly named supported units,
  exact checked conversion/arithmetic within the prototype's 12-place bound,
  no implicit Number coercion or silent rounding, no undefined absolute
  temperature arithmetic. Shared budgets terminate rather than truncate.
- Compatibility: normal builds enable `candidate-library`, retaining the
  explicit `--no-default-features` opt-out. No package version, host permission,
  dependency or JavaScript changes.
- See [approved function catalog and example](design/pure-library-source.md).

## Library catalog 1.1.0: new-meaning calls on, repeats held back

- Date: 2026-12-31
- Decision: Sajid asked for the library extension from #294 to be switched on
  without repeating wording the core already has. Catalog 1.1.0 turns on eight
  calls in every build with the pure library enabled (`--no-default-features`
  still opts out): `math.truncate`,
  `math.factorial`, `math.combinations`, `math.permutations`, `stats.product`,
  `stats.variance`, `stats.sample_variance` and `text.reverse`.
- Held back: the sixteen calls listed under "Same meaning as existing wording"
  in [the extension doc](design/library-extension.md) stay behind
  `candidate-library-extended` until Sajid decides on each.
- Note: `text.reverse` shares the word `reverse` with the list form
  `reverse scores`, but it works on text, which the list form cannot.
- See [runnable example](design/library-approved-extra.vilok).

## Library catalog 1.2.0: thirteen additional new-meaning calls

- Date: 2027-01-01 (Bangladesh local time).
- Decision: Sajid approved merging [PR #355](https://github.com/sazid63/ViLok/pull/355).
  Catalog 1.2.0 extends the approved closed catalog with exactly thirteen calls:
  - Text: `text.trim_start`, `text.trim_end`, `text.remove_prefix`,
    `text.remove_suffix`, `text.find_last`, `text.is_number`.
  - Statistics: `stats.standard_deviation`, `stats.sample_standard_deviation`,
    `stats.weighted_mean`, `stats.cumulative_sums`, `stats.sliding_sums`,
    `stats.moving_averages`.
  - Math: `math.percent_change`.
- Semantics: the approved literal qualified call form, checked arity and kinds,
  exact wide numeric intermediates and existing rounding rules, one-based Unicode
  scalar positions, bounded data and work. Domain errors remain catchable;
  resource exhaustion stops the run. See the [1.2.0 reference and runnable
  example](design/library-catalog-1-2.md).
- Compatibility: every build with the pure library enabled (`candidate-library`)
  exposes these thirteen and the approved earlier calls. Explicit
  `--no-default-features` remains an opt-out. The sixteen aliases listed in
  [the earlier extension](design/library-extension.md#same-meaning-as-existing-wording)
  retain their opt-in `candidate-library-extended` requirement and are not approved;
  the opt-in build names its catalog `1.2.0-candidate`.
- What was ruled out: no approval of other proposed functions, spellings or
  natural-language aliases; no changes to the package version, dependencies,
  runtime registration, resource policy or host permissions.
