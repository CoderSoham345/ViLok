# Work allowance for a block (proposal only)

Nothing here is built or approved. It adds no syntax today.

## The problem

A long session, such as the [expense tracker](../../examples/apps/README.md), ends when the run reaches 1,000,000 list steps. The stop is correct, but it comes without warning in the middle of a report, and everything typed is lost. The program could have shown its data as CSV first, if it had known to do so in time.

The aim is a way for a program to have one operation refused while there is still enough work left to save. A new run can then start from the saved text.

Two decided rules must stay true:

- `try` never catches a resource limit ([decision](../decisions.md#handling-a-failure-with-try)).
- Limits belong to the host. A program cannot read, raise or replace them (`src/budget.rs`).

## What work costs today

Measured on `8eb1445` ([#371](https://github.com/sazid63/ViLok/pull/371)) with a temporary counter that is not part of any change. The tracker held 50 expenses in 10 categories.

| Operation | Short words | Longest accented text |
| --- | ---: | ---: |
| One report | 19,872 | 89,932 |
| Show everything as CSV | 4,660 | 22,160 |

The same report costs 4.5 times more with longer text. An author cannot work out the cost of a report in advance, but can choose a ceiling that is high enough. Saving is much cheaper than reporting, so a small reserve is enough.

## Proposal

The wording is a placeholder. The rules are the proposal.

```text
try with 100000 steps leaving 50000
    set report to make_report using expenses
    show report
otherwise
    show "There is not enough work left for a report. Copy your data:"
    set sheet to library csv.format using expenses
    show sheet
    set finished to yes
end try
```

The first number is the block's **allowance**. The second is the **reserve**, which must still be there when the block ends.

1. **Whole number literals only.** Both are checked before the run. The allowance is at least 1, and together they are at most 1,000,000.
2. **Before the block:** if less than allowance plus reserve is left, the block does not start and the `otherwise` steps run.
3. **Inside the block:** an operation that would pass the allowance is refused before it changes anything. The rest of the block is skipped and the `otherwise` steps run.
4. **After the block:** steps that finished stay done, as in every `try`. Data failures are also caught, as today.
5. **Nested blocks:** an inner block must fit in what is left of the outer allowance. If it does not, the inner `otherwise` steps run. An `otherwise` block gets no allowance of its own.
6. **A plain `try` does not catch this refusal.** It passes through to the block that set the allowance.
7. **Every other limit still stops the run:** the run's own step limits, live storage, text size, output, answers and memory.
8. **Two counters:** a run counts started lines and list steps separately, each up to 1,000,000. Both numbers apply to each counter.

The run never gets more work than it has today. An allowance only takes a smaller part of the same budget.

### What the reserve promises

If a block starts, at least the reserve is left when it ends, whether it finished or was refused. If a block does not start, less may be left, because the program may have spent work since the last one. So an author needs:

> reserve ≥ the cost of saving + the work done between two guarded blocks

After a refusal the program should save and finish. If it keeps going, it spends the reserve.

### The tracker with these numbers

Calculated from the costs above, not run:

| | Short words | Longest accented text |
| --- | ---: | ---: |
| Reports today, then the run stops and the data is lost | 49 | 10 |
| Reports with this block, then the data is saved | 43 | 9 |
| Steps left at the refusal | 131,501 | 121,689 |

A few reports fewer, and nothing is lost.

## A trap for any design like this

`library csv.format` and `csv.parse` do their work first and charge for it afterwards (`src/engine/library_csv.rs`). A refused charge adds nothing to the counter. That is safe today, because the refusal ends the run.

If a program can catch the refusal, it is no longer safe. A loop could ask for a large conversion with an allowance of 1, be refused, and repeat. Each round does the work and pays almost nothing.

So this must come first:

- Every operation either charges before it works, or gets the remaining allowance as its own work limit. `library_markup.rs` and `library_pattern.rs` already pass on the remaining run steps in this way.
- When an operation is refused partway, the work it did is charged, up to the allowance.
- A test for each library function: many refused calls must use up the run.

I found this by reading the CSV code. I have not checked every other library function.

## What a program could learn

Each block tells the program one thing: whether at least that much work was left. By trying several sizes, a program could estimate what is left. That weakens "cannot read" a little, although it still cannot raise or replace a limit. The default limits are public, so this matters mainly for a host that sets its own. Literal numbers keep it coarse. This needs a decision.

## Other designs

| Design | Why not |
| --- | --- |
| Let `try` catch the run limit | Reverses a decided rule, and leaves no work for the `otherwise` steps |
| A `steps left` number | Reads the limit directly. Programs would depend on exact costs, which change between versions |
| Ask whether one operation will fit | A report is many operations. The answer for the first says nothing about the rest |
| A closing block the host runs once at the limit | Reveals nothing and is simple. But the run always ends there, and the program may have been stopped in the middle of a change. A good second choice |
| Save and restore the whole process | Exposes process state, and would carry a used-up budget into a new run |

## Continuing in a new run

The program saves its own records as text it chose to show. A person starts a new run and pastes the text, and `library csv.parse` checks it like any other input. The new run has its own full budget because a person started it. No process state is stored.

## Not covered

- The reserve is for steps only. Showing the saved text also needs room in the output budget, and building it needs room for live text. A nearly full table may need its own check.
- The `otherwise` steps cannot tell a data failure from a refused allowance.
- Reading, summing and report costs are not made smaller here.

## Tests an implementation needs

- Exactly enough work, and one step too few, at the start and inside the block.
- A refused operation leaves every value unchanged, for each collection type.
- Nested blocks, a plain `try` in between, task calls and loops.
- The reserve still holds after any admitted block.
- Refused calls in a loop still reach the run limit.
- The same result on every platform and in the browser.

I tried rules 2, 3, 5 and 6 and the reserve in a small throwaway model, with 100,000 random nested programs. The reserve, the allowance and the run limit held in all of them. When I removed the reserve from rule 2, the model found the mistake. It models the rules, not the engine.

## Decisions needed

1. Is it acceptable that a program can learn whether a chosen amount of work is left?
2. If not, is the closing block wanted instead?
3. Should one pair of numbers cover both counters?
4. Which words should it use?
5. Should `otherwise` be able to tell which kind of failure it caught?
