# Approved pure standard library (catalog 1.0.0)

The maintainer approved this source design on 2026-12-29. Functions are a
closed, versioned allowlist in the Rust interpreter, not dynamically imported
packages. Normal builds enable the compatible `candidate-library` feature;
`--no-default-features` opts out, and enabling the feature explicitly enables
its table, dictionary and nested-collection dependencies. No host permission
is required because all operations use supplied in-memory values.

```vilok
set result to library text.find using "café", "é"
show result
show library text.length using "café"
```

The function name is a literal qualified name, then `using`, then the
number of comma-separated inputs declared in the catalog. Inputs are existing
typed names or scalar literals. Calls are complete set/show expressions; use
an intermediate binding when composing several calls. No name or version is
computed from a string, no user code can register library entries, and an
unknown qualified name, incorrect arity, extra version clause or wrong kind
is a check-time error before any steps run. The 1.0.0 catalog is separate
from the package version. Existing tasks retain their positional grammar.

## Text

| Function | Input kinds | Result |
| --- | --- | --- |
| text.length | text | number |
| text.trim | text | text |
| text.find | text, text | one-based scalar position, or 0 if not found |
| text.slice | text, number, number | inclusive scalar range |
| text.contains, text.starts_with, text.ends_with | text, text | boolean |
| text.matches | text, pattern text | boolean |
| text.split_lines | text | list of text |
| text.join_lines | list of text | text |

Matching and indexing use Unicode scalar values, not grapheme clusters or
byte offsets. There is no invisible normalization or case folding. Empty
search needles, fractional/out-of-range positions and invalid wildcard
escapes are recoverable data errors. The wildcard matches the whole text:
`*` matches zero or more scalars, `?` one scalar, and a backslash escapes
only `*`, `?` or another backslash. The existing bounded wildcard model is
used, with a conservative cumulative work charge. Line splitting preserves
empty and trailing lines; CRLF pairs normalize to LF, and a lone CR or other control character is rejected because text list items do
not store controls. Joining uses LF. Existing unqualified text syntax remains
unchanged. Text differences (#199) are separate.

## JSON

`json.parse_text`, `json.parse_number`, and `json.parse_boolean` take JSON
text and return the named scalar. Reverse operations are
`json.format_text`, `json.format_number`, and `json.format_boolean`.
Append `_list`, `_dictionary` or `_nested_2` through `_nested_16` to the
typed name for a homogeneous list/dictionary or immutable nested-list shape.
The parse result is an actual ViLok value; formatting returns text, not a
host object. Empty collections retain their declared kind. JSON numbers use
the existing exact Number range. Mixed or incompatible shapes, duplicate
object keys, unsupported numeric values, null and malformed JSON fail rather
than coercing. Object keys are sorted deterministically on serialization.
Supported strings retain Unicode, and JSON-special characters are escaped
on output. Scalar JSON text supports LF, CR and tab, and rejects other controls;
collection strings and keys reject controls to preserve existing ViLok storage
contracts. No missing value is silently invented. Use `ask for text` or
format values in ViLok rather than escaping quotes in a source literal.

## CSV

```vilok
set expenses to table
    column item as text
    column amount as number
end table
add row "Tea, Masala", 12.50 to expenses
set encoded to library csv.format using expenses
set imported to library csv.parse using encoded, expenses
show cell amount of row 1 of imported
```

`csv.format(table) -> text`; `csv.parse(text, table) -> table`. The second
input supplies a checked schema, not initial rows. Imported tables have
a fresh binding, copied schema and independent ordered rows. The first CSV
row is a required exact header; every row must have the declared width
and exact types. Support quoted commas, doubled quotes, embedded LF/CRLF,
CRLF record endings, empty text and Unicode. Numbers are canonical exact
decimals; boolean CSV text is `true` or `false`. Serialization uses LF.
Text cells accept LF, CR and tab, but not terminal control sequences. No
filesystem access and no implicit spreadsheet formula execution. Both the
raw codec and typed-table bridge share the run work and retained storage
limits. Malformed or mismatched data fails atomically without mutating the
schema source.

## Quantities and units

| Function | Input kinds | Result |
| --- | --- | --- |
| units.quantity | number, text unit | immutable quantity |
| units.convert | quantity, text unit | quantity |
| units.add, units.subtract | quantity, quantity | quantity |
| units.scale | quantity, number | quantity |
| units.area | length quantity, length quantity | area quantity |
| units.magnitude | quantity | number |
| units.unit, units.dimension | quantity | text |

Supported dimensions: length (mm, cm, m, km), area (cm2, m2, km2), mass
(g, kg, t), volume (ml, l, cm3, m3), duration (ms, s, min, h) and
temperature (celsius, fahrenheit, kelvin). Long unit names recognized by
the reviewed prototype are also accepted. Units are never guessed. Explicit
conversion uses exact checked arithmetic, including affine temperature
conversions, with no implicit floating point or rounding; a nonterminating
result or one outside the 12-decimal/ordinary Number bounds fails. Addition,
subtraction and scale of absolute temperatures are rejected. Ordinary numbers
are not quantities, cross-dimension arithmetic fails, and conversion never
changes the original quantity. Read magnitude and unit explicitly before
comparisons.

## Shared limits and verification

Every call charges the shared run work ledger, then the operation charges
its input processing, output work and retained collection storage. The
same limits apply in native execution and the WASM playground. Size, storage,
depth and work limits terminate even inside `try`; malformed/invalid data can
be handled by `otherwise`. No operation opens a file, URL, subprocess or
credential.

The [runnable combined example](pure-library-source.vilok) covers text,
quantity scaling, typed JSON dictionary round-trip, and independent CSV
tables. Prototype and source-level tests document the other shapes and
negative cases.

A candidate [catalog 1.1.0 extension](library-extension.md) adds exact math,
list statistics and more text functions behind the opt-in
`candidate-library-extended` feature. It does not change this catalog.
