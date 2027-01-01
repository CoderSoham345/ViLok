# A form with several steps

This proposal-only Rust experiment for [issue #473](https://github.com/sazid63/ViLok/issues/473) models a wizard: a form split into steps, where an answer can decide which step comes next. It is built only by the Cargo test harness. It adds no ViLok wording, runtime behavior, dependency, window, file or network access.

## What is reused

Each step is one `Form` from `src/form_validation_prototype.rs`. Fields, drafts, error text, focus, validation and the accepted values all come from there. The wizard adds only the declared steps, the routes between them, the path taken and limits on all three. Turning keys into events is separate work in [issue #413](https://github.com/sazid63/ViLok/issues/413).

## The model

A step has an ID, a title, a form's fields and up to eight routes. Routes are checked in order against the values just accepted, and the first match wins. The last route must be the only one without a condition, so an accepted step always has somewhere to go.

A form needs valid starting values. List a field under `unanswered` to open it blank instead (`false` for a yes/no field), so that a required field has to be filled in.

The test fixture sets up a measurement calculator:

| Step | Fields | Next |
| --- | --- | --- |
| Size | Width, Convert units | Conversion if converting, otherwise Result |
| Conversion | Factor, Unit (optional) | Result |
| Result | Decimal places | Finish |

Each event names the step the user was looking at. A late event for another step, such as the second click of a double-click on Next, is refused.

| Event | What happens |
| --- | --- |
| Edit | Changes one draft. Nothing is accepted yet. |
| Next, step valid | Accepts the step, then opens the next one or finishes. |
| Next, step not valid | Stays on the step, with error text and focus on the first wrong field. |
| Back | Opens the previous step with the answers accepted there. Works even if the current step is not valid. |
| Cancel | Closes the wizard and drops everything typed. |

`answers()` gives nothing until the wizard finishes. It then lists the accepted values of the steps on the final path, in the order they were visited. Going back from Conversion and turning conversion off therefore leaves no conversion answers behind.

## Policies the host must choose

- **Earlier input.** `Keep` shows what was last typed when a step is entered forward again, even if it was not valid. `StartFresh` shows the starting values. Kept input is only a draft and is checked again on Next.
- **Loops.** `Refuse` rejects steps that can lead back to themselves. `AtMost(n)` allows each step up to *n* times on the current path. Every visit has its own answers, so a second visit cannot change an answer that an earlier route depended on. Going back frees a visit.

## Limits

| Limit | Value |
| --- | --- |
| Steps | 16 |
| Routes from one step | 8 |
| Steps waiting behind the current one | chosen by the host, 0 to 32 |
| Next and Back events | chosen by the host, 1 to 256 |
| Visits to one step on a path, when loops are allowed | chosen by the host, 2 to 33 |
| Fields per step, bytes per title, label or draft, work per form | the form's own limits: 16, 512 and 4,096 |

Edits use the form's work budget, which starts again whenever a form is opened. Next and Back use the move limit, including a Next that is rejected because the step is not valid. When moves run out, the user can still edit or cancel. Cancel never depends on a limit.

## Failures

Every refused call returns an error and changes nothing, including the remaining moves. To manage this, Next first submits a copy of the form, chooses the route and checks the limits. Only then does it submit the real form. An invalid step is a normal result, not an error: it adds error text, moves focus and uses one move, but accepts nothing.

A full history is refused. The oldest step is never dropped silently. A wizard is refused before it opens if a step cannot be reached, if a step has no route to the finish, or if a condition names a missing field, the wrong kind of field or a value that field can never accept, such as a number above its maximum.

The same declaration, policy and events always give the same result. There is no clock, randomness or hash order.

## Cost

With *S* steps, *F* fields per step, *R* routes per step and *H* steps of history:

| Operation | Time, not counting the length of text |
| --- | --- |
| Open a wizard | O(S² + S × F² + S × R × (F + S)) |
| Edit | O(F) |
| Next | O(F² + R × F + S + H) |
| Back | O(F²) |
| Answers | O(H × F²) |

The squared field count comes from the form, which finds a field by looking through its list. Memory is O((H + S) × F) values, each at most 512 bytes of text plus an error message.

## What is missing

- Conditions look only at the step being left, not at earlier steps.
- Each condition is checked alone. A route that never runs because an earlier one always matches first is not noticed, so a step reached only that way still counts as reachable.
- Every step needs at least one field, because a form does.
- The current form is read-only to the host, so Tab is not passed on. That belongs with key routing.
- There is no drawing, screen reader support or saving of unfinished input.

Run `cargo test --locked --test gui_wizard_navigation_prototype` to try the fixture, both policies and every limit at its exact edge.
