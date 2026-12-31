//! Isolated source-span and checked-program mapping prototype (#274).
//! No new syntax, no I/O, no dependencies. The live engine does not use it.
//!
//! # Coordinate convention
//!
//! This is the only place the units are defined; `docs/design/source-spans.md`
//! repeats this table.
//!
//! | Value | Unit | Counts from | End |
//! | --- | --- | --- | --- |
//! | [`SourceSpan`] (the only stored unit) | UTF-8 bytes of the original text, byte order mark included | 0 | exclusive |
//! | ViLok line (`line` fields, checker messages) | lines as `str::lines` splits them: LF or CRLF | 1 | - |
//! | [`ReaderPosition`] | ViLok line, and Unicode scalar values (`char`) | 1 and 1 | exclusive |
//! | [`EditorPosition`] (LSP) | editor line, and UTF-16 code units | 0 and 0 | exclusive |
//!
//! Every other position is computed from a byte offset by counting `char`s or
//! UTF-16 units from the start of its line. No unit is a displayed column: a
//! tab, a combining mark and each part of a joined emoji all count separately.
//! LSP also ends a line at a lone CR, which ViLok treats as a space, so an
//! editor line is counted separately and is not always "ViLok line minus 1".
//!
//! A CRLF is one line ending. The offset between its CR and LF has the same
//! reader and editor position as the CR: the end of that line's content.

use vilok::{
    budget::{self, Budgets},
    engine,
};

/// A half-open byte range `start..end` in the original source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceSpan {
    pub start: usize,
    pub end: usize,
}

/// 1-based line and 1-based column in Unicode scalar values, for people.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReaderPosition {
    pub line: usize,
    pub column: usize,
}

/// 0-based line and 0-based UTF-16 offset, for the Language Server Protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorPosition {
    pub line: usize,
    pub character: usize,
}

/// Where a checker or run message points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The whole statement on the named line, without indentation.
    Statement { line: usize, span: SourceSpan },
    /// The named line is blank or a note, so only the line itself is known.
    LineOnly { line: usize, span: SourceSpan },
    /// The message names no line of this source, such as a size limit.
    Unlocated,
}

impl Place {
    pub fn span(self) -> Option<SourceSpan> {
        match self {
            Self::Statement { span, .. } | Self::LineOnly { span, .. } => Some(span),
            Self::Unlocated => None,
        }
    }
}

/// Offsets for one source, valid whether or not the source passes the checker.
pub struct SourceMap<'a> {
    source: &'a str,
    /// Content of each ViLok line, without its line ending or leading byte order marks.
    lines: Vec<SourceSpan>,
    /// Byte offset where each editor line starts. Never empty.
    editor_starts: Vec<usize>,
}

impl<'a> SourceMap<'a> {
    /// Uses the checker's own source limit, so the tables stay bounded.
    pub fn new(source: &'a str, budgets: &Budgets) -> Result<Self, String> {
        budget::validate_source_len(source.len(), budgets)?;
        let text = source.trim_start_matches('\u{feff}');
        let mut start = source.len() - text.len();
        let mut lines = Vec::new();
        for raw in text.split_inclusive('\n') {
            let content = raw
                .strip_suffix('\n')
                .map_or(raw, |line| line.strip_suffix('\r').unwrap_or(line));
            lines.push(SourceSpan {
                start,
                end: start + content.len(),
            });
            start += raw.len();
        }
        let bytes = source.as_bytes();
        let mut editor_starts = vec![0];
        for (index, byte) in bytes.iter().enumerate() {
            if *byte == b'\n' || (*byte == b'\r' && bytes.get(index + 1) != Some(&b'\n')) {
                editor_starts.push(index + 1);
            }
        }
        Ok(Self {
            source,
            lines,
            editor_starts,
        })
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// The exact original text. `None` if the span is out of range or splits a character.
    pub fn slice(&self, span: SourceSpan) -> Option<&'a str> {
        self.source.get(span.start..span.end)
    }

    /// The statement on a 1-based line. `None` for blank lines, notes and missing lines.
    pub fn statement(&self, line: usize) -> Option<SourceSpan> {
        let content = *self.lines.get(line.checked_sub(1)?)?;
        let text = self.slice(content)?;
        let trimmed = text.trim();
        if trimmed.is_empty() || is_note(trimmed) {
            return None;
        }
        let start = content.start + (text.len() - text.trim_start().len());
        Some(SourceSpan {
            start,
            end: start + trimmed.len(),
        })
    }

    /// The offset to count up to: unchanged, except that between the CR and LF of
    /// a CRLF it is the CR. `None` inside a character or past the end.
    fn position_offset(&self, offset: usize) -> Option<usize> {
        let (before, after) = self.source.split_at_checked(offset)?;
        let inside_crlf = before.ends_with('\r') && after.starts_with('\n');
        Some(if inside_crlf { offset - 1 } else { offset })
    }

    /// Converts a byte offset by counting `char`s. `None` inside a character or past the end.
    /// Between the CR and LF of a CRLF, this is the end of the line's content.
    pub fn reader_position(&self, offset: usize) -> Option<ReaderPosition> {
        let offset = self.position_offset(offset)?;
        // Offset 0 before a byte order mark still belongs to line 1.
        let index = self
            .lines
            .partition_point(|line| line.start <= offset)
            .saturating_sub(1);
        let start = self.lines.get(index).map_or(offset, |line| line.start);
        // After a final line ending there is an empty last row with no ViLok line.
        if index + 1 == self.lines.len()
            && offset == self.source.len()
            && self.source.ends_with('\n')
        {
            return Some(ReaderPosition {
                line: index + 2,
                column: 1,
            });
        }
        let before = self.source.get(start..offset).unwrap_or("");
        Some(ReaderPosition {
            line: index + 1,
            column: before.chars().count() + 1,
        })
    }

    /// Converts a byte offset by counting UTF-16 units. `None` inside a character or past the end.
    /// Between the CR and LF of a CRLF, this is the end of the line's content.
    pub fn editor_position(&self, offset: usize) -> Option<EditorPosition> {
        let offset = self.position_offset(offset)?;
        let line = self.editor_starts.partition_point(|start| *start <= offset) - 1;
        let before = self.source.get(self.editor_starts[line]..offset)?;
        Some(EditorPosition {
            line,
            character: before.encode_utf16().count(),
        })
    }

    /// Start and exclusive end for an LSP range.
    pub fn editor_range(&self, span: SourceSpan) -> Option<(EditorPosition, EditorPosition)> {
        self.slice(span)?;
        Some((
            self.editor_position(span.start)?,
            self.editor_position(span.end)?,
        ))
    }

    /// Finds the place named by an engine message, including `Task 'name': Line 6: ...`.
    ///
    /// Only the engine's own prefix is read. Later text can hold a program's own
    /// words (`fail with "Line 1: ..."`), so it is never searched for a line.
    pub fn locate(&self, message: &str) -> Place {
        let Some(line) = message_line(message) else {
            return Place::Unlocated;
        };
        if let Some(span) = self.statement(line) {
            return Place::Statement { line, span };
        }
        match line.checked_sub(1).and_then(|index| self.lines.get(index)) {
            Some(&span) => Place::LineOnly { line, span },
            None => Place::Unlocated,
        }
    }
}

fn message_line(mut message: &str) -> Option<usize> {
    while let Some(rest) = message
        .strip_prefix("Task '")
        .or_else(|| message.strip_prefix("Procedure '"))
    {
        message = rest.split_once("': ")?.1;
    }
    let (line, _) = message.strip_prefix("Line ")?.split_once(':')?;
    line.parse().ok()
}

/// What a line does in a checked program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Runs as a step. A block's first line is a step too.
    Step,
    /// `otherwise` or `otherwise if ...`.
    Otherwise,
    /// A record field or table column.
    Part,
    /// `task ...`.
    Task,
    /// `end ...`.
    End,
}

/// One non-blank, non-note line of a checked program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    pub line: usize,
    pub role: Role,
    /// The statement without indentation or line ending.
    pub span: SourceSpan,
    /// Words as the checker splits them. Quoted text is one word, quotes included.
    pub words: Vec<SourceSpan>,
    /// Index of the instruction that opens the block around this one.
    pub parent: Option<usize>,
    /// For a block's first line: from its first byte to the end of its `end ...`.
    pub block: Option<SourceSpan>,
}

impl Instruction {
    /// The expression covering words `first..=last`, with the original spacing between them.
    pub fn expression(&self, first: usize, last: usize) -> Option<SourceSpan> {
        if first > last {
            return None;
        }
        Some(SourceSpan {
            start: self.words.get(first)?.start,
            end: self.words.get(last)?.end,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapError {
    /// The live checker refused the source. The message is unchanged.
    Rejected { message: String, place: Place },
    /// The checker accepted a block this prototype could not pair. This means the
    /// grammar moved on and the prototype must be updated; it never guesses.
    UnpairedBlock { line: usize },
}

/// Instruction spans for a source that passed the live checker.
pub struct CheckedMap<'a> {
    pub map: SourceMap<'a>,
    pub instructions: Vec<Instruction>,
}

impl<'a> CheckedMap<'a> {
    pub fn new(source: &'a str, budgets: &Budgets) -> Result<Self, MapError> {
        let map = SourceMap::new(source, budgets).map_err(|message| MapError::Rejected {
            message,
            place: Place::Unlocated,
        })?;
        if let Err(message) = engine::check_with_budgets(source, budgets) {
            let place = map.locate(&message);
            return Err(MapError::Rejected { message, place });
        }
        let mut instructions = Vec::new();
        for line in 1..=map.line_count() {
            if let Some(span) = map.statement(line) {
                instructions.push(Instruction {
                    line,
                    role: Role::Step,
                    span,
                    words: words(&source[span.start..span.end], span.start),
                    parent: None,
                    block: None,
                });
            }
        }
        pair_blocks(source, &mut instructions)?;
        Ok(Self { map, instructions })
    }

    /// The instruction on a 1-based line, for a trace event or a run message.
    /// A checked line holds at most one instruction.
    pub fn at_line(&self, line: usize) -> Option<usize> {
        self.instructions
            .binary_search_by_key(&line, |instruction| instruction.line)
            .ok()
    }

    /// Indexes of the blocks around an instruction, nearest first.
    pub fn enclosing(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.parent(index), |outer| self.parent(*outer))
    }

    fn parent(&self, index: usize) -> Option<usize> {
        self.instructions.get(index)?.parent
    }
}

/// Pairs each `end KIND` with its first line, then records parents and roles.
fn pair_blocks(source: &str, instructions: &mut [Instruction]) -> Result<(), MapError> {
    // From the bottom up, `end KIND` says exactly which first line to look for,
    // so `set x to record` is a block only when an `end record` closes it.
    let mut waiting: Vec<(usize, &str)> = Vec::new();
    for index in (0..instructions.len()).rev() {
        let words: Vec<&str> = instructions[index]
            .words
            .iter()
            .map(|word| &source[word.start..word.end])
            .collect();
        if let ["end", kind] = words[..] {
            instructions[index].role = Role::End;
            waiting.push((index, kind));
        } else if let Some(&(end, kind)) = waiting.last()
            && (words[0] == kind || matches!(words[..], ["set", _, "to", value] if value == kind))
        {
            waiting.pop();
            instructions[index].block = Some(SourceSpan {
                start: instructions[index].span.start,
                end: instructions[end].span.end,
            });
        }
        match words[0] {
            "otherwise" => instructions[index].role = Role::Otherwise,
            "task" => instructions[index].role = Role::Task,
            _ => {}
        }
    }
    if let Some(&(end, _)) = waiting.last() {
        return Err(MapError::UnpairedBlock {
            line: instructions[end].line,
        });
    }
    let mut open: Vec<(usize, usize, bool)> = Vec::new();
    for (index, instruction) in instructions.iter_mut().enumerate() {
        while open
            .last()
            .is_some_and(|(_, end, _)| *end <= instruction.span.start)
        {
            open.pop();
        }
        if let Some(&(parent, _, holds_parts)) = open.last() {
            instruction.parent = Some(parent);
            if holds_parts && instruction.role == Role::Step {
                instruction.role = Role::Part;
            }
        }
        if let Some(block) = instruction.block {
            let first = instruction.words[0];
            let holds_parts = &source[first.start..first.end] == "set";
            open.push((index, block.end, holds_parts));
        }
    }
    Ok(())
}

// The two functions below follow `is_note_line` and `words` in
// src/engine/parser.rs, which are private. The tests compare the results with
// the live checker. An approved integration would have the parser return offsets
// and delete these copies.

fn is_note(trimmed: &str) -> bool {
    trimmed
        .strip_prefix("note")
        .is_some_and(|rest| rest.chars().next().is_none_or(char::is_whitespace))
}

/// Splits a trimmed, already checked statement. `offset` is where it starts in the source.
/// Every comma outside quotes separates words here: the checker keeps `1,000`
/// together only to refuse it, so it never reaches a checked program.
fn words(statement: &str, offset: usize) -> Vec<SourceSpan> {
    let mut result = Vec::new();
    let mut text = statement;
    while !text.is_empty() {
        let size = if let Some(after) = text.strip_prefix('"') {
            after.find('"').map_or(text.len(), |end| end + 2)
        } else if text.starts_with(['(', ')', ',']) {
            1
        } else {
            text.find(|character: char| {
                character.is_whitespace() || matches!(character, '(' | ')' | ',')
            })
            .unwrap_or(text.len())
        };
        let start = offset + (statement.len() - text.len());
        result.push(SourceSpan {
            start,
            end: start + size,
        });
        text = text[size..].trim_start();
    }
    result
}
