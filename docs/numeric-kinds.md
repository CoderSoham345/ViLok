# Choosing an Approved Numeric Kind

Part of #266.

ViLok has two approved numeric kinds in default builds (see [decisions](decisions.md#fixed-shapes-immutable-nested-collections-and-explicit-bigdecimal) and [BigDecimal](design/big-decimal.md)).

## When to Choose Each Kind

- **Ordinary `number`:** Use for everyday exact base-ten calculations, loop bounds, indices, counts, records, lists, dictionaries, tables, and typed task signatures. Addition, subtraction, and multiplication stay exact within the supported range; division rounds quotients to at most **10 decimal places** by default.
- **`BigDecimal`:** Use when you need higher exact decimal precision than ordinary `number` supports, or when you want explicit per-division scale control (for example, `divide amount by divisor to 40 decimal places`). `BigDecimal` is a separate kind and cannot be used in collection fields or task signatures.

## Explicit Conversion, Narrowing Failures, and Rounding

- **No implicit widening:** Mixing `number` and `BigDecimal` in an operation is a **check-time error**.
- **Explicit conversion (both directions via text):**
  - Ordinary `number` to `BigDecimal`: `big decimal (text from small)`
  - `BigDecimal` to ordinary `number`: `number from (text from large)`
- **Narrowing fails instead of rounding:** Converting `BigDecimal` to `number` uses the ordinary `number` reader's range, scale, and input-size checks. It **never truncates or rounds implicitly**—a value outside `number`'s supported range or scale fails instead of being rounded.
- **Explicit rounding:**
  - Ordinary `number`: `round x to 2 places` (both default division rounding to at most 10 decimal places and explicit `round ... to N places` round **ties away from zero**).
  - `BigDecimal`: Division requires an explicit decimal-place count and rounds to nearest, **ties away from zero**.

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

### 2. Explicit Conversions in Both Directions

```vilok
set small to 2
set widened to big decimal (text from small)
show type of widened
show widened

set large to big decimal "1.5"
set narrowed to number from (text from large)
show type of narrowed
show narrowed
```

Actual CLI output:

```text
big decimal
2
number
1.5
```

### 3. Rejected Mixed-Kind Operation (No Implicit Widening)

Attempting to combine an ordinary `number` with a `BigDecimal` without explicit text conversion is rejected at check time:

```vilok
set small to 2
set precise to big decimal "1.000000000000000000001"
set mixed to small + precise
show mixed
```

Actual checker diagnostic (`cargo run --quiet -- check`):

```text
Line 3: Use two big decimals; Number is not implicitly promoted. No steps ran.
```

To combine them intentionally, convert explicitly through text instead of mixing kinds directly.

## Related Docs
- [Language Decisions](decisions.md#fixed-shapes-immutable-nested-collections-and-explicit-bigdecimal)
- [BigDecimal Design](design/big-decimal.md)
- [Decimal Example](../examples/decimal.vilok)
