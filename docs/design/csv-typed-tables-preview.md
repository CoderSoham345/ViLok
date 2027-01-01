# CSV conversion for typed tables preview

This is a candidate-only, in-memory Rust API. Callers provide CSV text and a
typed column schema; the code does not read or write files and does not add
ViLok commands.

The first row is a required header. Header names and order must exactly match
the supplied schema. Every data row must have the same number of fields and
each field must match its column type. Text values may be empty; empty numbers
and flags are errors. Numbers retain their exact decimal spelling and are
never parsed through floating point.

Quoted commas, doubled quotes, embedded LF/CRLF, CRLF row endings, and Unicode
are supported. Embedded CRLF inside a quoted value is normalized to LF;
serialization uses LF row endings. Fields are quoted only when required, with
quotes doubled. Values, including text that resembles spreadsheet formulas,
are preserved as text rather than altered.

`parse_table` checks the table schema limits before copying column names,
decodes the CSV and converts complete rows with one shared work counter, then
validates and appends the rows as one atomic batch. `format_table` validates
row, column, cell and total-byte limits before copying any table values, and
charges the copies and serialization to the same work budget. Both use
byte, row, column, per-cell, and total-work limits; an over-limit result
returns an error without truncating data or partially changing a table. Empty
tables serialize as a header row and parse back with their schema intact.

Dedicated integration tests compile the bridge in Cargo's normal test suite
and use only in-memory expense data, including quoted text, Unicode and exact
decimal values. They exercise schema/type errors, row/column/cell/byte/work
limits, and the pre-copy serialization checks. CSV parsing and serialization
remain a proposal, not a file permission or source-language feature.

## Bounded row-range export (proposal, issue #382)

`src/csv_range_prototype.rs` prototypes exporting a bounded slice of a
large typed table without changing ViLok syntax, host functions, or the
existing `csv.format` behavior. It is isolated like the typed-table
prototype and is exercised only by `tests/csv_range_prototype.rs`.

The proposed `CsvRowRange { start_row, row_count }` counts data rows
one-based; the header is not a data row and is always emitted. An empty
table accepts only start 1 with count 0. A non-empty table accepts a start
up to one past the final row, where count must be 0 and the result is the
header only. A range that extends past the final row is clamped to the
rows that exist, while a start of 0 or beyond one-past-the-end is an
error. Lines are joined with LF and there is no trailing newline, matching
the typed-table prototype.

Only the header and selected rows are scanned or copied, so exporting a
small range does not pay for the rest of the table. Before allocating the
output, the prototype computes the exact escaped UTF-8 size (header,
commas, LF joins, surrounding quotes, and doubled quotes) with checked
arithmetic and enforces the column, selected-row, per-cell, output-byte,
and work limits. Work is the output byte count plus one unit per visited
cell. Escaping quotes fields containing a comma, quote, LF, or CR, exactly
as the existing prototype does, so a range round-trips through the typed
CSV parser.
