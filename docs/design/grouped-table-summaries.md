# Grouped table summaries (#104; proposal, not enabled)

Candidate wording (one exact draft):
```vilok
set summary to group expenses by category
    count rows as entries
    total amount as total
    average amount as average
    minimum amount as minimum
    maximum amount as maximum
end group
```
This prototype uses the existing fixed-schema table and exact Number. Five mandatory named results, in that order; sum/average/min/max share one numeric input column. No SQL, omission, coercion, grouping expressions or optional values. Candidate-only code is tested directly, not registered with the parser, CLI or playground.

Group on one typed scalar: exact case-sensitive UTF-8 text, canonical Number value (2 equals 2.00) or boolean. Emit one row per distinct key in first-seen order, preserving its first cell spelling. The first output field keeps the key name and kind; the five following fields are ordinary Number. Aliases must be valid distinct column names and cannot collide with the key. Empty input yields the same six-field schema and zero rows. Unknown fields, a nonnumeric aggregate input, unrepresentable Number, or overflow yield no output table. Sum follows row order and can fail on intermediate overflow even if later rows would cancel it. For means apply ordinary checked division once: ten decimal places, ties away from zero.

Hand-worked synthetic budget: travel +10.25, food 0, travel −2.75, food −1, food 0. Travel: count 2, total 7.50, average 3.75, min −2.75, max 10.25. Food: count 3, total −1, average −0.3333333333, min −1, max 0. No amounts or categories are silently discarded.

Host TableBudget revalidates the input and caps output rows, columns, cells' byte lengths, logical payload and cumulative work. An additional bound limits distinct groups before growing accumulator storage. Accumulators borrow keys; O(groups) auxiliary state; O(rows × groups) bounded linear comparisons, with text comparison charged by length. Output payload is checked before appending each row; the derived table is published only on complete success. Input is never mutated. Host budget or allocation failures must remain uncatchable upon any later integration; public syntax requires a separate decision.
