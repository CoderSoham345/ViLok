# ViLok in one page

Save your program as plain UTF-8 text with a name like `hello.vilok`. Write one command per line. Use lowercase commands and straight double quotes. Blank lines are fine. A line starting with `note` is a note; ViLok skips it.

```text
show "What is your name?"
ask for text as name
show "Hello!" with name
```

`with` joins text and values into one piece of text with a space between each part: `"Hello!" with name` shows `Hello! Sam`. Quotes tell ViLok to show the exact words inside them. Without quotes, `name` means the answer you stored. The prompt uses the name you choose, so choose something clear.

## Keep a running total

```text
set total to 0
repeat 3 times
    ask for a number as price
    set total to total + price
end repeat
show "Total:" with total
```

`set` stores a value or replaces it. The right side uses the previous value. You can also store text with `set color to "blue"`. Keep each name either text or a number; names are lowercase letters with `_` between words, like `item_price`. A number prompt asks again until it gets a whole number, including negative numbers like `-3`.

Numbers can be signed whole numbers or exact decimals. Use `+`, `-`, `*` and `/` with spaces around the sign. Chain the same sign: `total + price + tax`. To mix signs, add brackets: `price + (price * tax)`. Division rounds longer results to ten decimal places. Use `round (total / 3) to 2 places` for explicit rounding. Ties round away from zero.

Use a number or a stored count after `repeat`. ViLok reads the count once. A zero count skips the block, so set any running total before the repeat starts.

## Make a choice

```text
if total is 0
    show "Nothing to pay."
otherwise
    show "Please pay at the counter."
end if
```

Compare with `is`, `is not`, `is more than`, `is less than`, `is at least` or `is at most`. The four ordering words work on numbers only; `is` and `is not` compare two numbers or two pieces of text, and capitalization matters. Join whole checks with `and` or with `or`, never both in one `if`: `if age is at least 13 and age is at most 19`. Leave out `otherwise` and its lines if you only need the first choice. Indent to help readers. Always write the closing words.

## Keep a list

```text
set groceries to list of "milk", "bread", "eggs"
show "Items:" with length of groceries
show item 1 of groceries
add "apples" to groceries
replace item 2 of groceries with "wholegrain bread"
remove item 3 from groceries
show groceries
```

`list of` makes a list of text or numbers, all one kind. Item numbers start at 1. `add` puts an item at the end; `remove` and `replace` use an existing item number. A missing item is an error. A list literal needs an item; ordinary lists hold scalars only. Use `for each` to visit items without changing the list.

For a known size, use `set cells to array of 3 numbers filled with 0` or `set grid to matrix of 2 rows and 3 columns filled with 0`. Visit a fixed array with the existing `for each cell in cells` loop; the source stays unchanged while it is being visited. For ragged immutable groups, use `set data to nested numbers depth 2 from ((1, 2.5), (), (7))` and `show leaf at 1, 2 of data`. See [fixed collections](design/fixed-collections-preview.md) and [nested values](design/nested-values-preview.md).

For higher precision, use `set amount to big decimal "1.000000000000000000001"` and `divide amount by divisor to 40 decimal places` with two BigDecimals. Ordinary Number stays unchanged; convert explicitly through text. See [BigDecimal](design/big-decimal.md).

## Look up a value by a key

```vilok
set prices to an empty dictionary of number
set key "Coffee" of prices to 250
set coffee to value of key "Coffee" in prices
show coffee
set names to keys of prices
set count to number of keys in prices
remove key "Coffee" from prices
```

A dictionary holds text keys and one declared scalar kind: number, text or boolean. Setting a key again replaces its value; missing reads and removals produce a data error. Keys compare exactly and keep insertion order. The list of keys is independent of the original dictionary. See [dictionary design](design/bounded-dictionaries.md).

## Store rows in a typed table

```vilok
set expenses to table
    column item as text
    column amount as number
end table
add row "Coffee", 250 to expenses
show cell amount of row 1 of expenses
set cell amount of row 1 of expenses to 275
show rows of expenses
remove row 1 from expenses
```

Table columns have fixed names and kinds (text, number or boolean). Add one value for each column, in order. Row numbers start at one and deleting a row shifts later rows. Read or update one cell by its column and row. `rows of` counts rows. See [the table design and ledger example](design/table-source.md).

## Calculate with matrices

After declaring numeric matrices, use `set rotated to transpose of grid`, `set totals to left matrix added to right matrix`, `set scaled to grid matrix scaled by 2`, or `set product to left matrix multiplied by right matrix`. Results have a fresh name and never change the input matrices. Addition needs equal shapes, multiplication needs matching inner dimensions, and scaling accepts an ordinary Number. [Example and bounds](design/matrix-arithmetic.md).

## Keep several different values together

```vilok
set dimensions to tuple of 12, 8, "cm"
show position 2 of dimensions
set width to 0
set height to 0
set unit to ""
set width, height, unit from dimensions
show unit
```

A tuple has two to eight fixed scalar positions. The position number must be a literal; unpack uses existing, distinct targets of matching kinds. A task can return a tuple with `give back tuple of amount, "kg"`. [Runnable example](design/tuple-source.vilok).

## Keep unique values in a set

```vilok
set visited to an empty set of text
add "Dhaka" to visited
add "Dhaka" to visited
show size of visited
if "Dhaka" is in visited
    show visited
end if
remove "Dhaka" from visited
```

Choose text, number or boolean. Sets preserve insertion order, ignore duplicates and treat missing removals as no-ops. [Set details](sets.md).

## Process queued items

```vilok
set pending to an empty queue of text
enqueue "first" into pending
set next to dequeue from pending
show next
set jobs to an empty priority queue of text
enqueue "cover" into jobs with priority 3
set urgent to dequeue from jobs
show urgent
```

Queues hold one scalar kind, use a fresh scalar result name, and remove oldest first (or highest priority first with stable ties). [Queue details](design/bounded-queues.md).

## Build a reusable report

```text
set scores to list of 4, 6, 9
set doubled to map scores using double
set passed to filter doubled using passing
set total as number to 0
for each score in passed
    set total to total + score
end for
set item_info to record
    price: 2.50
    amount: 0
end record
set amount of item_info to total
show amount of item_info
show median of scores
show percentile 90 of scores
show spread of scores
show modes of scores
do announce

task double using amount as number
    give back amount * 2
end task

task passing using score as number
    give back score is at least 12
end task

task announce
    show "Done"
end task
```

Use `set price as number to 2.50` to check the kind and `keep label as text to "ok"` for a constant. A task checks its typed inputs before any steps run, keeps private names and cannot use itself, even indirectly through another task or through a `do`, `map` or `filter` step. A task with no result uses `do`. Put definitions after your main steps. Record fields keep their kinds; `price of item_info` reads a field and `set price of item_info to 3` updates it.

Map returns the same kind of item; filter keeps items where its task returns yes. Both preserve order and leave the input alone. The task you name can be written before or after the task that uses it. `items 2 through 3 of scores` makes a new list, including both one-based positions. Statistics use bounded numeric lists; see [rules and examples](stats-library.md).

## Repeat with conditions or numbered positions

```text
repeat each place from 1 to 3
    show place
end repeat

repeat each place from 5 down to 1 by 2
    show place
end repeat

set ready to no
repeat while ready is no
    set ready to yes
end repeat
repeat until ready is yes
    show "Runs once"
end repeat
```

`repeat while` checks first; `repeat until` checks after the body. `break` leaves the nearest loop and `continue` skips the rest of its current round. The item in a for-each or numeric range belongs only to that loop. Endpoints are whole and inclusive; steps are positive whole numbers. Do not change a list while iterating it. Older `count from ... as ...` loops still run, but use `repeat each` for new scripts.

## Work with text

```text
ask for text as photo
show "Length:" with length of photo
if lowercase of photo ends with ".jpg"
    show uppercase of photo with "is a picture."
end if
```

`length of` counts Unicode scalar values in text (or the items in a list), not bytes or visual characters. A scalar value is one Unicode code point other than a surrogate. A visual character (grapheme cluster) can contain more than one scalar value. Check text with `contains`, `starts with` and `ends with`; capital letters matter, so use `lowercase of` or `uppercase of` on both sides to ignore them.

Tidy and take apart text the same way: `trimmed answer` drops spaces at both ends, `replace every "cat" with "dog" in story` changes all matches, `split row at ","` and `split sentence at spaces` make a list, `words joined by ", "` makes text again, and `letter 1 of name` or `letters 2 through 4 of name` pick Unicode scalar values, counting from 1. Both ends of a range are included. A position below 1 or past the end, or a range with its start after its end, is an error that `try` can catch.

### Count and index Unicode text

Save this example as `unicode.vilok` in UTF-8 and run `cargo run -- run unicode.vilok`. The first `é` is one precomposed scalar (U+00E9); the second `é` is `e` (U+0065) followed by a combining acute accent (U+0301). They may look alike, but ViLok does not normalize either spelling.

```text
set composed to "é"
set decomposed to "é"
set smile to "😀"
set thumbs to "👍🏽"
show length of composed
show length of decomposed
show length of smile
show length of thumbs
show letter 1 of decomposed
if letter 2 of decomposed is "́"
    show "The second scalar is the accent."
end if
show letters 1 through 2 of decomposed
show letter 1 of smile
show letter 1 of thumbs
show letters 1 through 2 of thumbs
try
    show letter 3 of decomposed
otherwise
    show "Out of range."
end try
```

The four lengths printed are `1`, `2`, `1`, and `2`. The decomposed text prints `e`, then the message confirming the accent, then `é` (both scalars together). The smile is one scalar even though it takes four UTF-8 bytes. The thumbs-up with skin tone may appear as one emoji, but it contains two scalars (U+1F44D and U+1F3FD): its first position gives `👍`, and its range 1 through 2 gives `👍🏽`. Finally, requesting a third scalar from the two-scalar decomposed text prints `Out of range.` via `otherwise`.

Candidate text search is also executable: `position of "World" in message` returns the one-based Unicode scalar-value position, or `0` when not found; `count "l" in message` counts non-overlapping matches. Matching is exact, and an empty search text causes a catchable error. This wording is not yet approved.

## Skip a failed step

```text
set people to 0
try
    set share to 30 / people
    show "Each person pays" with share
otherwise
    show "Nobody to split with."
end try
```

If a step inside `try` fails, such as dividing by zero or asking for a missing item, ViLok skips the rest of the `try` steps and runs the `otherwise` steps. Steps that already ran stay done. `otherwise` is required, so a failure is never silent. Running out of steps or output, or a closed answer box, still stops the program.

A candidate `error message` value is available only inside `otherwise`:

```text
try
    set amount to number from answer
otherwise
    show error message
end try
```

Candidate explicit failures use `fail with "message"`. A surrounding `try`
can catch this data failure, and `error message` in its handler reports the
message. A blank message is refused. This syntax is implemented but still
awaits approval.

## Change the quiz

Open `examples/quiz.vilok`. Change the question to `What is 6 + 6?`, the expected answer to `12`, and the hint to `The answer is 12.` Save the file. From the repository folder, run `cargo run -- run examples/quiz.vilok`.

Type `12` to see `Correct!`. Run it again and type `10` to see the hint. Try `examples/discount.vilok` to see a note, `*`, `-`, comparisons and `with`.

## Check your work

Run `vilok check hello.vilok`, then `vilok run hello.vilok`. From source, use `cargo run --` in place of `vilok`.

For editor or agent tooling, `vilok diagnostics hello.vilok` prints one JSON
diagnostic result with a line number and source excerpt. A valid program prints
`{"diagnostics":[],"passed":true}`.

The approved commands above are the core; [additional executable proposals](feature-inventory.md) are not yet settled. Names use lowercase English letters with `_` only between letters; the named words (`set`, `to`, `is`, `show`, `ask`, `for`, `text`, `number`, `as`, `if`, `otherwise`, `end`, `repeat`, `times`, `try`, `fail`, `contains`, `starts`, `ends`, `uppercase`, `lowercase`, `trimmed`, `every`, `split`, `spaces`, `joined`, `letter`, `letters`, `through`, `not`, `more`, `less`, `than`, `at`, `least`, `most`, `and`, `or`, `with`, `note`) are reserved. Text fits on one line without double quotes inside it. A program can nest 32 blocks and 32 brackets and run up to one million steps.

## Numeric range and candidate membership syntax

The range and loop-control forms below are approved. The separate membership check remains a proposal:

```text
repeat each place from 1 to 5
    if place is 2
        continue
    end if
    show place
    if place is 4
        break
    end if
end repeat

set names to list of "Maya", "Asha"
if "Maya" is in names
    show "Found Maya"
end if
```

Ranges count upward by default and accept `down to` or a positive `by` step.
`continue` skips the rest of the current loop round. `break` leaves the nearest
loop. Both are errors outside a loop. See
[range and membership details](design/control-and-membership.md).

## Candidate list processing

The following examples mix approved sublists/filter with other executable but unapproved proposals (see the [feature inventory](feature-inventory.md)):

```text
set prices to list of 12.5, 30, 8.25
set first_price to first item of prices
set last_price to last item of prices
set location to position of 30 in prices
set matches to count 30 in prices
set selected to items 1 through 2 of prices
set expensive to filter prices using is_expensive
set ordered to sorted prices
show sum of prices
show minimum of prices
show maximum of prices
show average of prices

task is_expensive using price as number
    give back price is more than 20
end task
```

`position` returns `0` when no item matches. Item positions start at `1`, so
`0` is outside the list and is always missing for this operation. Copies,
reverse, combine, sort, filter and unique operations make separate bounded
lists. A filter with no matches returns an empty list. Reading its first or
last item reports a clear error; its sum is 0, and its minimum, maximum and
average report empty-list errors. Text and numeric kinds cannot be mixed. See
[the list-processing candidate](design/data-processing.md).

## Approved repeat-while, constants and task composition

```text
keep limit to 5
set turn to 0
repeat while turn is less than limit
    set turn to turn + 1
    show turn
end repeat
```

`keep` creates a name that cannot be reassigned or mutated. `repeat while`
checks a full comparison or yes/no value before each round. `break` and
`continue` keep their nearest-loop behavior. See
[the control composition candidate](design/control-composition.md).

`repeat until` runs the body, then checks a full
comparison or yes/no value:

```text
set balance to 3
repeat until balance is 0
    set balance to balance - 1
end repeat
```

An executable candidate for additional choices is `otherwise if`:

```text
if age is more than 65
    show "Senior"
otherwise if age is more than 17
    show "Adult"
otherwise
    show "Child"
end if
```

Use one exact `otherwise if` chain and close the whole chain once with
`end if`. It is implemented for maintainer review and is not approved syntax.

Two more condition candidates are available for review:

```text
if score is between 50 and 100
    show "Passed"
end if

if name is not empty
    show name
end if
```

`between` includes both limits. `is empty` and `is not empty` currently work
on text.

The older range spelling remains available for existing scripts; prefer `repeat each` in new code:

```text
count from 1 to 10 as place
    show place
end count

count from 10 to 1 by 2 as place
    show place
end count
```

The implemented compatibility aliases `stop repeating` and `skip this item` remain accepted; use the approved `break` and `continue` forms for new scripts.

Candidate list insertion, clearing and natural membership can be combined:

```text
set numbers to list of 10, 20, 30
insert 15 at position 2 of numbers
if numbers contains 20
    show "Found"
end if
clear numbers
show length of numbers
```

Candidate Unicode-safe first and last character access:

```text
set message to "Hello!"
show first letter of message
show last letter of message
```

Candidate numeric and text helpers:

```text
show 2 to the power of 3
show square root of 81
show 15 percent of 200
show round 12.567 up
show round 12.567 down

set repeated to "Ha" repeated 3 times
set clean to remove "a" from "banana"
show before "-" in "Ada-Lovelace"
show after "-" in "Ada-Lovelace"
```

Approved list transformation with typed tasks:

```text
set doubled to map numbers using double
set large to filter numbers using at_least_two
```

Candidate record and text helpers:

```text
set copied to copy of product
show fields of product
clear product
show padded left "Ada" to 5
show text from yes
```
