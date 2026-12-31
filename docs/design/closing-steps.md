# Closing steps before a run stops (proposal only)

Nothing here is built, and it adds no syntax today. Sajid chose the direction on 2026-12-31: a graceful save or exit that the host controls, as a proposal only. The words and numbers below are still open.

## The problem

A long session, such as the [expense tracker](../../examples/apps/README.md), ends when the run reaches 1,000,000 list steps. The stop is correct, but it can come in the middle of a report, and everything typed is lost. The program could have shown its data as CSV first.

The aim is that the program's typed records can be saved before the run ends. A new run can then start from the saved text.

These decided rules stay true:

- `try` never catches a resource limit ([decision](../decisions.md#handling-a-failure-with-try)).
- Limits belong to the host. A program cannot read, raise or replace them (`src/budget.rs`).
- A run never gets more work than its limit.

## Proposal

The program says what to do when the run must stop. The host decides when that is.

```text
set expenses to table
    column item as text
    column amount as number
end table

keep working
    note The whole session goes here: the menu, the questions, the reports.
when work runs out
    show "This session is out of work. Copy your data:"
    set sheet to library csv.format using expenses
    show sheet
end keep
```

The words are placeholders. The rules are the proposal.

1. **One block, in the main steps only.** It cannot be inside a task, a loop or another block. Both parts need at least one step.
2. **The host keeps a closing reserve.** It is part of the run's limit, not extra. With a limit of 1,000,000 and a reserve of 50,000, the session gets 950,000. A program without the block has the full limit, exactly as today.
3. **At the stop,** the operation that does not fit is refused before it changes anything. Every open block and task call ends. No `try` catches this.
4. **The closing steps run once,** using only the reserve. Then the run ends with today's limit message and exit code 1. The session never continues.
5. **If the reserve runs out too,** the run stops at once, as today.
6. **If the session ends by itself,** the closing steps do not run, and the program carries on after `end keep` as usual.
7. **Closing steps cannot use `ask`.** The run is over, so there is nothing to choose.
8. **Names follow the `otherwise` rule.** The session can stop at any line, so closing steps can use only names set before `keep working`.
9. **Two counters.** A run counts started lines and list steps separately. Each has its own reserve, and either one can start the closing steps.

### What the program learns

Nothing before the stop. It cannot ask how much work or reserve there is, and it cannot use the stop to try again. The host may tell the person that a session is nearly out of work, in its own window and not through the program.

### What the program must still do right

Each operation changes everything or nothing, but a session can stop between two of them. If adding an expense also updates a total in a second step, the total can be one behind. Closing steps should save the records themselves and not rely on values worked out from them.

## Costs that set the reserve

Measured in list steps on `8eb1445` ([#371](https://github.com/sazid63/ViLok/pull/371)) with a temporary counter that is not part of any change. That change affects inserting and updating, not CSV.

| Operation | List steps |
| --- | ---: |
| Tracker report, 50 expenses, short words | 19,872 |
| Tracker report, 50 expenses, longest accented text | 89,932 |
| Tracker CSV, 50 expenses, short words | 4,660 |
| Tracker CSV, 50 expenses, longest accented text | 22,160 |
| CSV of 512 short rows | 47,164 |
| CSV of 200 rows with 120 bytes of text each | 101,660 |

CSV costs about 4 steps per stored byte for the larger tables, so a table near 64 KiB would need roughly 260,000.

For the tracker, 50,000 is enough. Calculated from these costs, not run:

| Tracker, 50 expenses | Short words | Longest accented text |
| --- | ---: | ---: |
| Reports today, then the data is lost | 49 | 10 |
| Reports with a reserve of 50,000, then the data is saved | 47 | 9 |

One fixed reserve does not suit every program. A small one cannot save a full table, and a large one takes a quarter of every session. The host could offer a few sizes, or the checker could refuse closing steps on tables that may not fit. This is open.

## A full table cannot always be saved

A table may hold 64 KiB of stored text. `library csv.format` has its own limit on the text it makes, and commas and line ends count toward that. With #371's opt-in feature on, I filled a table with 512 rows of 120 bytes of text and an amount each. The table accepted all of them, and `csv.format` then stopped the run with "CSV formatting exceeds a resource limit or cannot reserve checked storage."

That stop cannot be caught, so a program can hold records that it cannot save as one CSV text. Closing steps would fail in the same way. On main, the same program reaches the step limit after about 125 rows, so filling a table row by row does not get this far. I did not check imported tables. Until that changes, a program must keep its own smaller limits, as the tracker does. A fix could be a larger CSV limit, a smaller table limit, or saving a range of rows.

## Why the program cannot get free work

`library csv.format` and `csv.parse` do their work first and charge for it afterwards (`src/engine/library_csv.rs`). If the charge is refused, nothing is added to the counter. In a design where a program can catch the refusal, a loop could repeat a large conversion for almost nothing.

Here the refusal happens at most twice in a run: once at the end of the session and once in the closing steps. After each one the program has no way back. Operations should still charge before they work where they can, but this design does not depend on it.

## Continuing in a new run

The program shows its own records as text. A person starts a new run and pastes the text, and `library csv.parse` checks it like any other input. The new run has its own full budget because a person started it. No process state is stored or shown.

## Not covered

- **Other limits still stop the run at once:** live storage, text size, output, answers and memory. The reserve is for steps only. Showing the saved text also needs room in the output budget, and building it needs room for live text.
- **A closed answer box** also loses the records today. The same closing steps could run then, but it is a separate decision.
- Reports do not get cheaper.

## Earlier design, not chosen

The first version of this note let the author write an allowance and a reserve on a `try`. The program could continue after a refusal, but it could also find out how much work was left by trying different sizes, and every library function would first have to stop charging late. Letting `try` catch the limit, or giving the program a `steps left` number, breaks the decided rules directly.

## Tests an implementation needs

- Exactly enough work, and one step too few, for the session and for the closing steps, on both counters.
- The closing steps run once at most, and never after a normal end.
- Stops inside nested blocks, loops, task calls and `try`, and in the middle of each collection's operations. Every value is as it was before the refused operation.
- Total work never passes the run's limit.
- A program without the block behaves exactly as before.
- The same result on every platform and in the browser.

## Decisions needed

1. How large is the reserve, and may a host offer more than one size?
2. Should a closed answer box also run the closing steps?
3. Which words should it use?
4. Should the CSV limit and the table limit be made to fit each other first?
