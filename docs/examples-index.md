# ViLok examples index

Every example in this index is covered by `tests/examples.rs` unless noted
otherwise. Examples marked **Candidate** use syntax that is implemented in the
interpreter but not yet approved as stable language behavior.

| Example | Status | Demonstrates |
| --- | --- | --- |
| [decimal.vilok](../examples/decimal.vilok) | Stable | Exact decimals, multiplication, division and rounding |
| [discount.vilok](../examples/discount.vilok) | Stable | Notes, arithmetic, comparisons and alternatives |
| [expense-ledger.vilok](../examples/expense-ledger.vilok) | Candidate ([decisions](decisions.md)) | Expense summaries and list processing |
| [inventory-calculator.vilok](../examples/inventory-calculator.vilok) | Candidate ([decisions](decisions.md)) | Records, quantities and inventory totals |
| [list-basics.vilok](../examples/list-basics.vilok) | Candidate ([decisions](decisions.md)) | List creation and bounded mutation |
| [list-search.vilok](../examples/list-search.vilok) | Candidate ([decisions](decisions.md)) | Search and membership expressions |
| [menu-calculator.vilok](../examples/menu-calculator.vilok) | Candidate ([decisions](decisions.md)) | Reusable tasks and menu calculations |
| [packing.vilok](../examples/packing.vilok) | Stable | Repeat input, text checks and totals |
| [practice.vilok](../examples/practice.vilok) | Stable | Quiz rounds and answer feedback |
| [price.vilok](../examples/price.vilok) | Stable | A basic calculation |
| [quiz.vilok](../examples/quiz.vilok) | Stable | Interactive input and retry behavior |
| [range-control.vilok](../examples/range-control.vilok) | Candidate ([decisions](decisions.md)) | Candidate ranges and membership |
| [reading.vilok](../examples/reading.vilok) | Stable | Text and reading examples |
| [record-basics.vilok](../examples/record-basics.vilok) | Candidate ([decisions](decisions.md)) | Candidate record creation and field updates |
| [approved-core-syntax.vilok](../examples/approved-core-syntax.vilok) | Stable ([decisions](decisions.md#core-grammar)) | All eight approved grammar choices, compatibility alias and nearest-loop control |
| [candidate-score-report.vilok](../examples/candidate-score-report.vilok) | Stable ([decision table](design/core-candidates.md)) | Tasks, records, loops, typed variables and list processing in one report |
| [response-times.vilok](../examples/response-times.vilok) | Stable ([semantics](stats-library.md)) | Median, percentile and spread without changing the input |
| [savings.vilok](../examples/savings.vilok) | Stable | Repeat input and savings totals |
| [shopping.vilok](../examples/shopping.vilok) | Stable | Shopping totals and customer input |
| [student-marks.vilok](../examples/student-marks.vilok) | Candidate ([decisions](decisions.md)) | Numeric list summaries and sorting |
| [task-composition.vilok](../examples/task-composition.vilok) | Candidate ([decisions](decisions.md)) | Candidate task composition |
| [task-list-calculator.vilok](../examples/task-list-calculator.vilok) | Candidate ([decisions](decisions.md)) | Candidate tasks with list inputs |
| [text-tidy.vilok](../examples/text-tidy.vilok) | Stable | Text cleanup, split, join and search |
| [try-basics.vilok](../examples/try-basics.vilok) | Stable ([specification](specification.md)) | Approved `try` failure handling |
| [control-flow-candidates.vilok](../examples/control-flow-candidates.vilok) | Candidate ([decisions](decisions.md)) | Candidate otherwise-if, repeat-until, empty text and count ranges |
| [text-adventure.vilok](../examples/text-adventure.vilok) | Stable | Interactive choice and text comparison |
| [contact-list.vilok](../examples/contact-list.vilok) | Candidate ([decisions](decisions.md)) | In-memory candidate records |
| [unit-converter.vilok](../examples/unit-converter.vilok) | Stable | Decimal and percentage-style conversion |
| [restaurant-billing.vilok](../examples/restaurant-billing.vilok) | Stable | Subtotal, tax and total |
| [room-paint-calculator.vilok](../examples/room-paint-calculator.vilok) | Stable | Explicit units, decimal arithmetic, rounding and paint quantity calculation |
| [word-frequency.vilok](../examples/word-frequency.vilok) | Candidate ([decisions](decisions.md)) | Splitting and counting list values |
| [todo-list.vilok](../examples/todo-list.vilok) | Candidate ([decisions](decisions.md)) | Adding, replacing and removing list items |
| [payroll-demo.vilok](../examples/payroll-demo.vilok) | Candidate ([decisions](decisions.md)) | Fictional payroll records and deductions |
| [interactive-calculator.vilok](../examples/interactive-calculator.vilok) | Candidate ([decisions](decisions.md)) | Candidate task composition and reusable arithmetic |

### Additional approved source examples

- [Fixed arrays and matrices](design/fixed-collections-preview.vilok) — exact shape, scalar reads and writes.
- [Immutable nested values](design/nested-values-preview.vilok) — ragged typed groups and one-based paths.
- [BigDecimal](../examples/candidates/big-decimal.vilok) — exact high precision and explicit rounding.
- [Combined collections and BigDecimal](../examples/candidates/combined-source-preview.vilok) — all three and approved numeric statistics. Historical file names are retained for compatibility.
