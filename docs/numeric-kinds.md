# Choosing an Approved Numeric Kind

Part of #ISSUE_NUM.

ViLok has two approved numeric kinds in default builds (see [decisions](decisions.md#fixed-shapes-immutable-nested-collections-and-explicit-bigdecimal) and [BigDecimal](design/big-decimal.md)).

## When to Choose Each Kind

- **Ordinary `number`:** Use for everyday exact base-ten calculations, loop bounds, indices, counts, records, lists, dictionaries, tables, and typed task signatures. Addition, subtraction, and multiplication stay exact within the supported range; division rounds quotients to at most **10 decimal places** by default.
- **`BigDecimal`:** Use when you need higher exact decimal precision than ordinary `number` supports, or when you want explicit per-division scale control (for example, `divide amount by divisor to 40 decimal places`). `BigDecimal` is a separate kind and cannot be used in collection fields or task signatures.

## Explicit Conversion and Rounding

- **No implicit widening:** Mixing `number` and `BigDecimal` in an operation is a **check-time error**.
- **Explicit conversion:** Convert between `number` and `BigDecimal` explicitly through text (no automatic promotion).
- **Explicit rounding (ordinary `number`):** Use `round x to 2 places`. Both default division rounding (to at most 10 decimal places) and explicit `round ... to N places` round **ties away from zero**.

## Representative Calculations

### 1. Precision-Sensitive Exact Decimal Calculation (`examples/decimal.vilok`)

```vilok
set price to 19.99
set quantity to 3
set total to price * quantity
set average to total / 3
set rounded to round average to 2 places
show "Total:" with total
show "Average:" with rounded
```

Actual CLI output (`cargo run --quiet -- run examples/decimal.vilok`):

```text
Total: 59.97
Average: 19.99
```

### 2. Rejected Mixed-Kind Operation (No Implicit Widening)

Attempting to combine an ordinary `number` with a `BigDecimal` without explicit text conversion is rejected at check time:

```vilok
set small to 2
set precise to big decimal "1.000000000000000000001"
set mixed to small + precise
show mixed
```

To combine them intentionally, convert explicitly through text instead of mixing kinds directly.

## Related Docs
- [Language Decisions](decisions.md#fixed-shapes-immutable-nested-collections-and-explicit-bigdecimal)
- [BigDecimal Design](design/big-decimal.md)
- [Decimal Example](../examples/decimal.vilok)