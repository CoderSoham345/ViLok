# Source spans and checked-program mapping (#274)

**Proposal only.** This adds an isolated Rust prototype and tests. The parser, interpreter, `vilok diagnostics`, language server and browser are unchanged. There is no new syntax, permission or dependency.

Today a checker or run message names a line, and each tool works out the rest. `vilok diagnostics` prints the trimmed line, and the [language server](../lsp-prototype.md) underlines the whole line. The [trace prototype](../execution-trace.md) also records only a line. This design gives them one shared way back to the original text.

## Coordinate convention

One unit is stored: the byte offset. Everything else is computed from it when needed.

| Value | Unit | Counts from | End |
| --- | --- | --- | --- |
| `SourceSpan` (stored) | UTF-8 bytes of the original text, byte order mark included | 0 | exclusive |
| ViLok line, as in checker messages | lines ending in LF or CRLF | 1 | - |
| `ReaderPosition`, for people | ViLok line and Unicode scalar values (Rust `char`), as `length of` counts | 1 and 1 | exclusive |
| `EditorPosition`, for the Language Server Protocol (LSP) | editor line and UTF-16 code units | 0 and 0 | exclusive |

How each conversion works:

- **Span to text:** slice the original source. A span that is out of range or splits a character gives nothing instead of a wrong slice.
- **Offset to reader position:** find the ViLok line that holds the offset, count the `char`s before it on that line, then add 1.
- **Offset to editor position:** find the editor line that holds the offset, then count the UTF-16 units before it on that line.
- **Checker line to span:** take that line and trim white space from both ends, as the checker does.

No unit is a displayed column. A tab counts as 1. A letter with a separate combining accent counts as 2. For example, in `show "😀" with 1` the word `with` starts at byte 12, reader column 10 and editor character 10.

Four edges to know:

- A byte order mark takes 3 bytes and 1 UTF-16 unit on the first editor line. Reader columns skip it. An editor that removes the mark must send the text it kept.
- A lone CR ends a line in LSP but is only a space in ViLok. Editor lines are therefore counted separately.
- A CRLF is one line ending. The offset between its CR and LF has the same reader and editor position as the CR: the end of that line's content. In `show 1` followed by CRLF, bytes 6 and 7 are both reader column 7 and editor character 6, and byte 8 starts the next line. Only the computed position moves: a stored span keeps its exact bytes, so converting that position back gives the CR, not the original offset.
- After a final line ending, editors show one more empty row. Both positions can point there, but it is not a ViLok line.

## What the prototype maps

`SourceMap` works on any source within the existing `Budgets::source_bytes` limit, including one the checker refuses. `locate` reads an engine message and returns one of three places:

| Place | Meaning |
| --- | --- |
| `Statement` | The exact statement on the named line |
| `LineOnly` | The named line is blank or a note |
| `Unlocated` | The message names no line in this source, such as a size limit |

`locate` reads only the engine's own prefix, such as `Line 6:` or `Task 'outer': Task 'inner': Line 10:`. A program can write its own `fail with "Line 1: ..."`, so later text is never searched.

`CheckedMap` first runs the live checker, so it never decides what is valid ViLok. For an accepted program it lists every line that holds a statement, with:

- its line, role and exact span;
- the span of each word, and of any run of words, so an expression keeps its original spacing;
- the block or task around it, and for a block's first line, the span through its `end`.

A checked line holds at most one instruction, so a trace event's line finds its instruction directly.

If the checker accepts a block the prototype cannot pair, it returns `UnpairedBlock`. That signals a grammar change instead of guessing.

## Limits

- Messages name a line, so an error maps to a whole statement. Picking a word out of the message text would be a guess.
- An error inside a task maps to the line in the task. The message names the task but not the calling line, so the call is not mapped.
- `expression` takes word positions from the caller. The parser's expression tree is private.
- The prototype copies the parser's private note and word-splitting rules. Tests compare them with the live checker on the runnable examples.
- Finding where a name is defined or used belongs to #278, and test blocks belong to #129.

## Live changes to consider later

None of these are made here. Each needs Sajid's decision.

1. Have `words` in `src/engine/parser.rs` return each word's offset, and keep a span in `Step` and in checker errors. The copied rules could then be deleted and errors could point at one word.
2. Add the span to `vilok diagnostics` as a new optional field, and use it in the language server.
3. Correct the line for an error in an `otherwise if` check. `parse_otherwise` does not update the current line first, so the message names an earlier line. In this program the mistake is on line 3 but the message says line 2:

   ```text
   if 1 is 1
     show "a"
   otherwise if nope is 1
     show "b"
   end if
   ```

4. Name the task's line when the checker refuses value-returning tasks that call each other. That message always says line 1, which may be blank or unrelated. (Tasks run with `do` are different: the checker accepts them, and the call-depth error at run time names a real line.)

The prototype maps the line it is given, so items 3 and 4 point at the wrong statement until the checker changes.

## Files and checks

- `src/source_span_prototype.rs`
- `tests/source_span_prototype.rs`

```sh
cargo test --locked --test source_span_prototype
```
