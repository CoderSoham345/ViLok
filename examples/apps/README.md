# Practical ViLok applications

These are runnable offline CLI applications, written entirely in ViLok using
the currently approved language. Interactive examples accept line-by-line
user input, validate
it, store typed data in memory, and produce usable reports. They do not read or
write files, connect to services, or persist data between runs. The default
build includes the required collection features.

## Hydrostatic dam force

Solve an engineering numerical-integration exercise from seven equally
spaced measured widths (0 to 60 m above the dam base). Composite Simpson's
1/3 rule integrates horizontal hydrostatic force and its moment about the
base. The input data are embedded in the program; no prompts are needed.

```sh
cargo run --locked -- check examples/apps/hydrostatic-dam.vilok
cargo run --locked -- run examples/apps/hydrostatic-dam.vilok
```

Expected output:

```text
Force (N): 2547984000
Moment about base (N m): 55982400000
Line of action above base (m): 21.97
```

See the [engineering showcase](../../README.md#engineering-showcase-hydrostatic-force-on-a-dam)
for the diagram and problem. The example assumes static water pressure on a
vertical face; it does not assess structural stability or design safety.

## Water meter report

Run:

```sh
cargo run --locked -- check examples/apps/water-meter-report.vilok
cargo run --locked -- run examples/apps/water-meter-report.vilok
```

Enter a daily target in litres, an initial cumulative meter reading, and seven
daily closing readings. The program rejects decreasing readings and out-of-range
numbers. It prints each day's consumption and how far it exceeds the chosen
target, together with weekly total, average, median, earliest peak day, number
of above-target days and remaining allowance (or excess). Identical successive
readings are allowed and mean zero consumption. This is a consumption reporting
aid, not a leak diagnosis.

Example input, one answer per line (also suitable for playground Input lines):

```text
100
1000
1075
1195
1195
1290
1410
1480
1575
```

The report totals 575 L, averages 82.14 L per day, has median 95 L, peaks on
day 2 at 120 L, records two above-target days and leaves 125 L of the weekly
allowance.

Language features: typed table columns and row/cell access, mutable numeric
list, exact arithmetic, median and average, a typed reusable task, bounded
ranges, conditional branches and repeat-until-valid input.

## Parcel dispatch planner

```sh
cargo run --locked -- check examples/apps/parcel-dispatch-planner.vilok
cargo run --locked -- run examples/apps/parcel-dispatch-planner.vilok
```

Enter a payload capacity in kilograms, a whole parcel count from 1 to 20, then
a destination and weight for each parcel. The program trims destination names
and rejects blanks and invalid weights. A parcel is accepted only when its
weight fits the remaining selected capacity; otherwise it is deferred. A
manifest preserves arrival order and generates a separate accepted-by-destination
summary with count and total weight. The planner is greedy, not an optimal
packing algorithm; it is a demonstration of bookkeeping, not a vehicle-loading
or carrier recommendation. Destination keys are case-sensitive.

Example input:

```text
10
5
east
2.5
west
8
east
1.25
north
6.25
west
0.5
```

The planner accepts three parcels (east 3.75 kg total and north 6.25 kg),
defers two for a total of 8.5 kg, and reports 10 kg loaded, zero remaining
capacity and 100% use. Both deferred parcels are still visible in the manifest.

Language features: typed tables, typed numeric dictionaries with computed text
keys, missing-key recovery through `try`, insertion-ordered key snapshots,
for-each, exact decimal arithmetic, rounding and a typed reusable task.

## Expense tracker

```sh
cargo run --locked -- check examples/apps/expense-tracker.vilok
cargo run --locked -- run examples/apps/expense-tracker.vilok
```

Choose from a numbered menu to add, list, correct or remove expenses, set a
budget for a category, see a report, or show everything as CSV. The report lists
the largest category first with its share of the total, and says how much of each
budget is left or by how much it was exceeded. Categories ignore capitals and
outer spaces, so `Food` and `food` count together. A blank category becomes
`other`.

Amounts run from 0.01 to 1000000 with at most two decimal places, and everything
is assumed to be in one currency. Removing an expense asks first. Nothing is
saved when the program closes: choose 7 and copy the CSV lines to keep them.

Example input, one answer per line. The blank line is the blank category:

```text
1
Coffee
Food
4.5
1
Bus pass
travel
12
1
Lunch
food
11.25
1
Gum

0.99
5
food
15
5
travel
30
6
8
```

The report it prints:

```text
REPORT
food 15.75 (54.8%)
  OVER budget by 0.75 of 15.00
travel 12.00 (41.8%)
   18.00 left of 30.00
other 0.99 (3.4%)
Total: 28.74 from 4 expenses
Largest: Bus pass 12.00
```

It holds up to 50 expenses and 20 categories, counting categories that only have
a budget. Descriptions can have up to 40 characters and category names up to 20.
At a limit it says so, adds nothing and keeps what is there. A category is free
again once its last expense and its budget are gone.

These limits keep a full tracker well inside one run, but not an endless session:
the run still ends at 1,000,000 list steps, and nothing typed is kept. A full
tracker printed 8 reports with the longest accented text and 48 with ordinary
short words before that happened.

Language features: a typed table with row updates and removal, typed number
dictionaries for budgets and for counting categories in use, `try` for missing
keys, typed tasks for checking answers and showing money, `repeat until`, and the
`csv.format` and `json.format_number` library calls.

## Inventory manager

Run:

```sh
cargo run --locked -- check examples/apps/inventory-manager.vilok
cargo run --locked -- run examples/apps/inventory-manager.vilok
```

Tracks up to 50 inventory items in memory with monotonically increasing stable IDs
(removed IDs are never reused), case-insensitive search across SKU/name/category,
four deterministic sort modes (ID, Name A–Z, Quantity low-first, Line value high-first),
restock/sell stock adjustments that refuse negative stock, a typed `record` summary
with low-stock alerts, and an atomic CSV text save/restore round-trip (`csv.format` /
`csv.parse`) that validates headers, types, non-negative bounds, and unique IDs/SKUs
before touching existing inventory. Works strictly offline in memory with no
filesystem, persistent storage, or network access.

Language features: typed `record` state, typed table with row updates/removal,
typed dictionaries for uniqueness validation, `sorted` text lists, `contains`
search, `try`/`otherwise` atomic restore recovery, and `csv.format`, `csv.parse`,
`json.format_number`, `json.format_text`, `json.parse_text`, and `math.truncate`.

## Verify

```sh
cargo test --locked --test practical_apps
cargo test --locked --no-default-features --test practical_apps
```

Automated integration checks run the compiled CLI and compare its output with
the shared playground execution path. They check successful reports, invalid
answers, ties, zero consumption, entirely deferred loads, partial load use,
corrected and removed expenses, budgets, a full expense tracker, and explicit compatibility builds that opt out of a required table,
dictionary or library feature. This does not claim a separate browser UI or persistent
storage feature.