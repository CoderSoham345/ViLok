# Practical ViLok applications

These are runnable offline CLI applications, written entirely in ViLok using
the currently approved language. They accept line-by-line user input, validate
it, store typed data in memory, and produce usable reports. They do not read or
write files, connect to services, or persist data between runs. The default
build includes the required collection features.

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

## Verify

```sh
cargo test --locked --test practical_apps
cargo test --locked --no-default-features --test practical_apps
```

Automated integration checks run the compiled CLI and compare its output with
the shared playground execution path. They check successful reports, invalid
answers, ties, zero consumption, entirely deferred loads, partial load use,
and explicit compatibility builds that opt out of the required table or
dictionary feature. This does not claim a separate browser UI or persistent
storage feature.