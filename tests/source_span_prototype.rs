#![forbid(unsafe_code)]

#[path = "../src/source_span_prototype.rs"]
mod source_span_prototype;
#[path = "../src/trace_prototype.rs"]
mod trace_prototype;

use source_span_prototype::{
    CheckedMap, EditorPosition, MapError, Place, ReaderPosition, Role, SourceMap, SourceSpan,
};
use std::{fs, path::Path};
use trace_prototype::{TraceEvent, TraceKind};
use vilok::{budget::Budgets, engine};

/// Mixed line endings, blank lines, notes, tabs and multi-byte text on purpose.
/// `e\u{301}` is an e plus a combining accent: one shape, two `char`s.
const NESTED: &str = concat!(
    "note caf\u{e9} \u{1f600}\r\n",                                 // 1
    "\r\n",                                                         // 2
    "set total to 0\n",                                             // 3
    "repeat 2 times\r\n",                                           // 4
    "\tif total is 0\n",                                            // 5
    "\n",                                                           // 6
    "\t\tshow \"\u{1f600} e\u{301}\" with (total + (1 * 2))  \r\n", // 7
    "   note inside a block\n",                                     // 8
    "\totherwise if total is 1\n",                                  // 9
    "\t\tshow \"one\"\n",                                           // 10
    "\tend if\n",                                                   // 11
    "\tset total to half using total, 4\n",                         // 12
    "end repeat\n",                                                 // 13
    "set card to record\n",                                         // 14
    "  name: \"\u{65e5}\u{672c}\"\n",                               // 15
    "end record\n",                                                 // 16
    " \t \n",                                                       // 17
    "task half using value as number, parts as number\n",           // 18
    "\n",                                                           // 19
    "  set result to value / parts\n",                              // 20
    "  give back result\n",                                         // 21
    "end task",                                                     // 22, no final line ending
);

fn map(source: &str) -> SourceMap<'_> {
    SourceMap::new(source, &Budgets::default()).unwrap()
}

fn checked(source: &str) -> CheckedMap<'_> {
    match CheckedMap::new(source, &Budgets::default()) {
        Ok(checked) => checked,
        Err(error) => panic!("{error:?}\n{source}"),
    }
}

fn span_of(source: &str, text: &str) -> SourceSpan {
    assert_eq!(source.matches(text).count(), 1, "{text:?} must be unique");
    let start = source.find(text).unwrap();
    SourceSpan {
        start,
        end: start + text.len(),
    }
}

fn at(line: usize, character: usize) -> EditorPosition {
    EditorPosition { line, character }
}

fn reader(line: usize, column: usize) -> ReaderPosition {
    ReaderPosition { line, column }
}

/// The live checker's message and the place it maps to.
fn rejected(source: &str) -> (String, Place) {
    match CheckedMap::new(source, &Budgets::default()) {
        Err(MapError::Rejected { message, place }) => (message, place),
        Err(other) => panic!("{other:?}"),
        Ok(_) => panic!("unexpectedly passed the checker: {source:?}"),
    }
}

fn run(source: &str) -> (Vec<u8>, Result<(), String>) {
    let mut output = Vec::new();
    let result = engine::check(source)
        .unwrap()
        .run(&mut std::io::empty(), &mut output);
    (output, result)
}

/// Every tracked example the live checker accepts, in a fixed order.
fn accepted_examples() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    for folder in ["examples", "examples/candidates", "docs/design"] {
        for entry in fs::read_dir(root.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path
                .extension()
                .is_some_and(|extension| extension == "vilok")
            {
                let source = fs::read_to_string(&path).unwrap();
                if engine::check(&source).is_ok() {
                    found.push((path.display().to_string(), source));
                }
            }
        }
    }
    found.sort();
    assert!(found.len() >= 25, "only {} examples passed", found.len());
    found
}

#[test]
fn instructions_slice_the_original_text_exactly() {
    let checked = checked(NESTED);
    let found: Vec<_> = checked
        .instructions
        .iter()
        .map(|i| (i.line, i.role, checked.map.slice(i.span).unwrap()))
        .collect();
    assert_eq!(
        found,
        [
            (3, Role::Step, "set total to 0"),
            (4, Role::Step, "repeat 2 times"),
            (5, Role::Step, "if total is 0"),
            (
                7,
                Role::Step,
                "show \"\u{1f600} e\u{301}\" with (total + (1 * 2))"
            ),
            (9, Role::Otherwise, "otherwise if total is 1"),
            (10, Role::Step, "show \"one\""),
            (11, Role::End, "end if"),
            (12, Role::Step, "set total to half using total, 4"),
            (13, Role::End, "end repeat"),
            (14, Role::Step, "set card to record"),
            (15, Role::Part, "name: \"\u{65e5}\u{672c}\""),
            (16, Role::End, "end record"),
            (
                18,
                Role::Task,
                "task half using value as number, parts as number"
            ),
            (20, Role::Step, "set result to value / parts"),
            (21, Role::Step, "give back result"),
            (22, Role::End, "end task"),
        ]
    );
}

#[test]
fn nested_statements_know_every_enclosing_block() {
    let checked = checked(NESTED);
    let around = |line| -> Vec<usize> {
        checked
            .enclosing(checked.at_line(line).unwrap())
            .map(|index| checked.instructions[index].line)
            .collect()
    };
    assert_eq!(around(3), []);
    assert_eq!(around(4), []);
    assert_eq!(around(7), [5, 4]);
    assert_eq!(around(10), [5, 4]);
    assert_eq!(around(11), [5, 4]);
    assert_eq!(around(12), [4]);
    assert_eq!(around(14), []);
    assert_eq!(around(15), [14]);
    assert_eq!(around(20), [18]);

    let block = |line: usize| {
        let index = checked.at_line(line).unwrap();
        checked.instructions[index].block.map(|span| {
            let text = checked.map.slice(span).unwrap();
            (text.lines().next().unwrap(), text.lines().last().unwrap())
        })
    };
    assert_eq!(block(4), Some(("repeat 2 times", "end repeat")));
    assert_eq!(block(5), Some(("if total is 0", "\tend if")));
    assert_eq!(block(14), Some(("set card to record", "end record")));
    assert_eq!(
        block(18),
        Some((
            "task half using value as number, parts as number",
            "end task"
        ))
    );
    assert_eq!(block(7), None);
}

#[test]
fn removing_an_end_makes_the_live_checker_name_the_paired_first_line() {
    let checked = checked(NESTED);
    let mut tried = 0;
    for instruction in &checked.instructions {
        let Some(block) = instruction.block else {
            continue;
        };
        let end = NESTED[..block.end].rfind("end ").unwrap();
        let broken = format!("{}note{}", &NESTED[..end], &NESTED[block.end..]);
        let (message, place) = rejected(&broken);
        let expected = instruction.line;
        assert!(
            message.starts_with(&format!("Line {expected}:")),
            "{message}"
        );
        assert_eq!(place, statement_on(&broken, expected));
        tried += 1;
    }
    assert_eq!(tried, 4);
}

/// Finds a statement with no help from the prototype.
fn statement_on(source: &str, line: usize) -> Place {
    let text = source.lines().nth(line - 1).unwrap();
    let start = text.as_ptr() as usize - source.as_ptr() as usize;
    let start = start + text.find(|c: char| !c.is_whitespace()).unwrap();
    Place::Statement {
        line,
        span: SourceSpan {
            start,
            end: start + text.trim().len(),
        },
    }
}

#[test]
fn words_and_expressions_keep_original_offsets() {
    let checked = checked(NESTED);
    let slices = |line| -> Vec<&str> {
        checked.instructions[checked.at_line(line).unwrap()]
            .words
            .iter()
            .map(|word| checked.map.slice(*word).unwrap())
            .collect()
    };
    let show = &checked.instructions[checked.at_line(7).unwrap()];
    assert_eq!(
        slices(7),
        [
            "show",
            "\"\u{1f600} e\u{301}\"",
            "with",
            "(",
            "total",
            "+",
            "(",
            "1",
            "*",
            "2",
            ")",
            ")"
        ]
    );
    assert_eq!(show.words[7], {
        let outer = span_of(NESTED, "(1 * 2)");
        SourceSpan {
            start: outer.start + 1,
            end: outer.start + 2,
        }
    });
    assert_eq!(show.expression(6, 10), Some(span_of(NESTED, "(1 * 2)")));
    assert_eq!(
        show.expression(3, 11),
        Some(span_of(NESTED, "(total + (1 * 2))"))
    );
    assert_eq!(show.expression(3, 12), None);
    assert_eq!(show.expression(4, 3), None);
    assert_eq!(
        slices(12),
        ["set", "total", "to", "half", "using", "total", ",", "4"]
    );
    assert_eq!(slices(15), ["name:", "\"\u{65e5}\u{672c}\""]);

    // The checker refuses grouped digits, so a comma always separates words.
    for grouped in ["show 1,000", "set l to list of 100,200"] {
        let (message, place) = rejected(grouped);
        assert!(message.contains("without commas"), "{message}");
        assert_eq!(place, statement_on(grouped, 1));
    }

    // Several spaces, tabs, a no-break space, a comma inside text and a lone CR
    // all sit between or inside words. ViLok treats a lone CR as a space.
    let odd = "set \t names\u{a0}to  list of \"a, b\",\"c\"\r";
    let checked = self::checked(odd);
    let found: Vec<_> = checked.instructions[0]
        .words
        .iter()
        .map(|word| checked.map.slice(*word).unwrap())
        .collect();
    assert_eq!(
        found,
        ["set", "names", "to", "list", "of", "\"a, b\"", ",", "\"c\""]
    );
}

#[test]
fn byte_scalar_and_utf16_columns_are_told_apart() {
    let map = map(NESTED);
    // Line 7: two tabs, `show `, a quote, then the emoji.
    let line = NESTED.find("\t\tshow ").unwrap();
    let emoji = NESTED[line..].find('\u{1f600}').unwrap() + line;
    assert_eq!(emoji - line, 8);
    assert_eq!(map.reader_position(emoji), Some(reader(7, 9)));
    assert_eq!(map.editor_position(emoji), Some(at(6, 8)));

    // The emoji is 4 bytes, 1 scalar, 2 UTF-16 units. The combining accent is
    // 2 bytes, 1 scalar, 1 UTF-16 unit, and is not merged with its letter.
    let with = NESTED[emoji..].find("with").unwrap() + emoji;
    assert_eq!(with - line, 18);
    assert_eq!(map.reader_position(with), Some(reader(7, 15)));
    assert_eq!(map.editor_position(with), Some(at(6, 15)));

    let text = span_of(NESTED, "\"\u{65e5}\u{672c}\"");
    assert_eq!(text.end - text.start, 8);
    assert_eq!(map.reader_position(text.end), Some(reader(15, 13)));
    assert_eq!(map.editor_range(text), Some((at(14, 8), at(14, 12))));

    // No unit may point inside a character.
    assert_eq!(map.reader_position(emoji + 1), None);
    assert_eq!(map.editor_position(emoji + 1), None);
    let split = SourceSpan {
        start: emoji + 1,
        end: with,
    };
    assert_eq!(map.slice(split), None);
    assert_eq!(map.editor_range(split), None);
    assert_eq!(map.editor_position(NESTED.len() + 1), None);

    // A family emoji: one shape, 18 bytes, 5 scalars, 8 UTF-16 units.
    let family = "show \"\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\" with 1";
    let map = self::map(family);
    let quote = family.rfind('"').unwrap();
    assert_eq!(quote, 24);
    assert_eq!(map.reader_position(quote), Some(reader(1, 12)));
    assert_eq!(map.editor_position(quote), Some(at(0, 14)));
}

#[test]
fn a_wrong_mapping_fails_on_this_fixture() {
    type Convert = fn(&str, usize) -> EditorPosition;
    fn line_start(source: &str, offset: usize) -> usize {
        source[..offset].rfind('\n').map_or(0, |index| index + 1)
    }
    fn row(source: &str, offset: usize) -> usize {
        source[..offset].matches('\n').count()
    }
    // Slow, obvious and independent of the prototype.
    let right: Convert = |source, offset| {
        let before = &source[line_start(source, offset)..offset];
        at(row(source, offset), before.encode_utf16().count())
    };
    let wrong: [(&str, Convert); 4] = [
        ("bytes used as UTF-16", |source, offset| {
            at(row(source, offset), offset - line_start(source, offset))
        }),
        ("scalars used as UTF-16", |source, offset| {
            let before = &source[line_start(source, offset)..offset];
            at(row(source, offset), before.chars().count())
        }),
        ("blank lines skipped", |source, offset| {
            let start = line_start(source, offset);
            let before = &source[start..offset];
            let rows = source[..start]
                .lines()
                .filter(|line| !line.trim().is_empty());
            at(rows.count(), before.encode_utf16().count())
        }),
        ("indentation dropped", |source, offset| {
            let before = &source[line_start(source, offset)..offset];
            at(
                row(source, offset),
                before.trim_start().encode_utf16().count(),
            )
        }),
    ];
    let checked = checked(NESTED);
    let offsets: Vec<usize> = checked
        .instructions
        .iter()
        .flat_map(|i| i.words.iter().flat_map(|word| [word.start, word.end]))
        .collect();
    let agrees = |convert: Convert| {
        offsets
            .iter()
            .all(|&offset| checked.map.editor_position(offset) == Some(convert(NESTED, offset)))
    };
    assert!(agrees(right));
    for (name, convert) in wrong {
        assert!(!agrees(convert), "the fixture did not notice: {name}");
    }
}

#[test]
fn checker_errors_map_to_the_failing_statement() {
    for (source, line, text) in [
        // Nested, after blank lines, a note and multi-byte text.
        (
            "\u{feff}note \u{1f600}\r\n\r\nrepeat 2 times\r\n\tif 1 is 1\r\n\r\n\t\tshow \"\u{e9}\" with nope \r\n\tend if\r\nend repeat\r\n",
            6,
            "show \"\u{e9}\" with nope",
        ),
        // The first line, straight after a byte order mark.
        ("\u{feff}show nope", 1, "show nope"),
        // A line that cannot even be split into words.
        ("show 1\n\n  show \"\u{1f600}\n", 3, "show \"\u{1f600}"),
        // Inside a task called from an earlier line.
        (
            "set x to one using 1\n\ntask one using n as number\n\n  set y to n + nope\n  give back y\nend task\n",
            5,
            "set y to n + nope",
        ),
        // Inside a record.
        (
            "set r to record\n\n  a: 1\n  b: nope\nend record\n",
            4,
            "b: nope",
        ),
    ] {
        let (message, place) = rejected(source);
        assert!(message.starts_with(&format!("Line {line}:")), "{message}");
        let span = span_of(source, text);
        assert_eq!(place, Place::Statement { line, span });
        assert_eq!(map(source).slice(span), Some(text));
    }
}

#[test]
fn run_errors_in_called_tasks_map_to_the_task_line_not_the_call() {
    let source = concat!(
        "note \u{1f600}\n",
        "set r to outer using 0\n",
        "\n",
        "task outer using x as number\n",
        "  set q to inner using x\n",
        "  give back q\n",
        "end task\n",
        "task inner using y as number\n",
        "\n",
        "  give back 1 / y\n",
        "end task\n",
    );
    let checked = checked(source);
    let message = run(source).1.unwrap_err();
    assert!(
        message.starts_with("Task 'outer': Task 'inner': Line 10:"),
        "{message}"
    );
    let span = span_of(source, "give back 1 / y");
    assert_eq!(
        checked.map.locate(&message),
        Place::Statement { line: 10, span }
    );
    let index = checked.at_line(10).unwrap();
    let task = checked.enclosing(index).next().unwrap();
    assert_eq!(
        checked.map.slice(checked.instructions[task].span),
        Some("task inner using y as number")
    );
}

#[test]
fn only_the_engine_prefix_can_name_a_line() {
    let source = "show 1\n\nfail with \"Line 1: Task 'x': Line 2: no\"\n";
    let message = run(source).1.unwrap_err();
    assert!(message.contains("Line 1:"), "{message}");
    let map = map(source);
    assert_eq!(map.locate(&message), statement_on(source, 3));
    for message in [
        "",
        "Line",
        "Line x: no",
        "Line 0: no",
        "Line 99: no",
        "Line 99999999999999999999999: no",
        "Task 'x'",
        "Input ended. Line 1: no",
    ] {
        assert_eq!(map.locate(message), Place::Unlocated, "{message:?}");
    }
    // A message can name a line with no statement. That is reported, not hidden.
    let blank = Place::LineOnly {
        line: 2,
        span: SourceSpan { start: 7, end: 7 },
    };
    assert_eq!(map.locate("Line 2: no"), blank);
    assert_eq!(blank.span(), Some(SourceSpan { start: 7, end: 7 }));
}

#[test]
fn trace_events_find_their_instruction_by_line() {
    let checked = checked(NESTED);
    let event = TraceEvent {
        step: 4,
        line: 7,
        kind: TraceKind::Line,
    };
    let index = checked.at_line(event.line).unwrap();
    let span = checked.instructions[index].span;
    assert_eq!(
        checked.map.slice(span),
        Some("show \"\u{1f600} e\u{301}\" with (total + (1 * 2))")
    );
    for line in [0, 1, 2, 6, 8, 17, 19, 23] {
        assert_eq!(checked.at_line(line), None, "line {line}");
    }
}

#[test]
fn files_without_statements_have_no_instructions() {
    for (source, lines, end) in [
        ("", 0, at(0, 0)),
        ("\u{feff}", 0, at(0, 1)),
        ("\n", 1, at(1, 0)),
        ("\n\r\n \t\n", 3, at(3, 0)),
        ("\n\n  ", 3, at(2, 2)),
        ("note only", 1, at(0, 9)),
    ] {
        let checked = checked(source);
        assert!(checked.instructions.is_empty(), "{source:?}");
        assert_eq!(checked.map.line_count(), lines, "{source:?}");
        assert_eq!(source.trim_start_matches('\u{feff}').lines().count(), lines);
        assert_eq!(
            checked.map.editor_position(source.len()),
            Some(end),
            "{source:?}"
        );
        assert_eq!(checked.map.statement(0), None);
        assert_eq!(checked.map.statement(lines + 1), None);
    }
    assert_eq!(map("").reader_position(0), Some(reader(1, 1)));
    assert_eq!(map("\n").reader_position(1), Some(reader(2, 1)));
    // There is no text for an error on an empty file to point at.
    assert_eq!(map("").locate("Line 1: no"), Place::Unlocated);
}

#[test]
fn the_last_line_maps_the_same_with_any_ending() {
    for (ending, end_reader, end_editor) in [
        ("", reader(2, 9), at(1, 9)),
        ("\n", reader(3, 1), at(2, 0)),
        ("\r\n", reader(3, 1), at(2, 0)),
    ] {
        let source = format!("show 1\nshow \"\u{1f600}\"{ending}");
        let checked = checked(&source);
        let last = checked.instructions.last().unwrap();
        assert_eq!((last.line, checked.map.line_count()), (2, 2));
        assert_eq!(last.span, span_of(&source, "show \"\u{1f600}\""));
        assert_eq!(
            checked.map.editor_range(last.span),
            Some((at(1, 0), at(1, 9)))
        );
        let end = source.len();
        assert_eq!(checked.map.editor_position(end), Some(end_editor));
        assert_eq!(checked.map.reader_position(end), Some(end_reader));
    }
}

#[test]
fn errors_found_at_the_end_of_the_file_point_at_real_text() {
    for ending in ["", "\n", "\r\n", "\n\n \n"] {
        for (body, line, text) in [
            // The checker names the block that was never closed.
            ("show 1\nif 1 is 1\n  show 2", 2, "if 1 is 1"),
            (
                "repeat 2 times\n\n  if 1 is 1\n  end if",
                1,
                "repeat 2 times",
            ),
            ("try\n  show 1", 1, "try"),
            ("show 1\n\ntask a\n  show 2", 3, "task a"),
            ("set r to record\n  a: 1", 1, "set r to record"),
            // An `end` with nothing open is on the last statement itself.
            ("show 1\nend if", 2, "end if"),
        ] {
            let source = format!("{body}{ending}");
            let (message, place) = rejected(&source);
            assert!(message.starts_with(&format!("Line {line}:")), "{message}");
            let start = source.lines().take(line - 1).map(|l| l.len() + 1).sum();
            let span = SourceSpan {
                start,
                end: start + text.len(),
            };
            assert_eq!(place, Place::Statement { line, span }, "{source:?}");
            assert_eq!(map(&source).slice(span), Some(text));
        }
    }
}

#[test]
fn editor_lines_count_a_lone_carriage_return() {
    // Valid ViLok: the lone CR is a space, so this is one ViLok line, two editor lines.
    let source = "set a\rto 5\r\nshow a";
    let checked = checked(source);
    assert_eq!(checked.map.line_count(), 2);
    let set = &checked.instructions[0];
    assert_eq!(
        checked.map.editor_range(set.span),
        Some((at(0, 0), at(1, 4)))
    );
    assert_eq!(
        checked.map.reader_position(set.words[2].start),
        Some(reader(1, 7))
    );
    assert_eq!(
        checked
            .map
            .editor_position(checked.instructions[1].span.start),
        Some(at(2, 0))
    );
}

/// CRLF after text, after nothing and at the end of the file, plus a lone CR.
/// Bytes: line 1 is 0..13, line 2 is 15..15, line 3 is 17..27, the file ends at 29.
const CRLF: &str = "show \"\u{e9}\u{1f600}\"\r\n\r\nset a\rto 5\r\n";

/// Offsets of each CR that starts a CRLF in `CRLF`. The next offset is between CR and LF.
const CRLF_AT: [usize; 3] = [13, 15, 27];

#[test]
fn reader_positions_between_cr_and_lf_stay_at_the_end_of_the_line() {
    let map = map(CRLF);
    for (cr, end, next) in [
        (CRLF_AT[0], reader(1, 10), reader(2, 1)),
        (CRLF_AT[1], reader(2, 1), reader(3, 1)),
        (CRLF_AT[2], reader(3, 11), reader(4, 1)),
    ] {
        assert_eq!(&CRLF[cr..cr + 2], "\r\n");
        assert_eq!(map.reader_position(cr), Some(end), "at CR {cr}");
        assert_eq!(map.reader_position(cr + 1), Some(end), "after CR {cr}");
        assert_eq!(map.reader_position(cr + 2), Some(next), "after LF {cr}");
    }
}

#[test]
fn editor_positions_between_cr_and_lf_stay_at_the_end_of_the_line() {
    let map = map(CRLF);
    for (cr, end, next) in [
        (CRLF_AT[0], at(0, 10), at(1, 0)),
        (CRLF_AT[1], at(1, 0), at(2, 0)),
        (CRLF_AT[2], at(3, 4), at(4, 0)),
    ] {
        assert_eq!(&CRLF[cr..cr + 2], "\r\n");
        assert_eq!(map.editor_position(cr), Some(end), "at CR {cr}");
        assert_eq!(map.editor_position(cr + 1), Some(end), "after CR {cr}");
        assert_eq!(map.editor_position(cr + 2), Some(next), "after LF {cr}");
    }

    // A range may end there too. Its text still includes the CR.
    let span = SourceSpan { start: 0, end: 14 };
    assert_eq!(map.editor_range(span), Some((at(0, 0), at(0, 10))));
    assert_eq!(map.slice(span), Some("show \"\u{e9}\u{1f600}\"\r"));
}

#[test]
fn a_lone_carriage_return_is_not_treated_as_half_of_a_crlf() {
    for (source, cr, before, after) in [
        // Inside a statement.
        (CRLF, 22, (reader(3, 6), at(2, 5)), (reader(3, 7), at(3, 0))),
        // At the end of the file, with no LF to follow.
        (
            "show 1\r",
            6,
            (reader(1, 7), at(0, 6)),
            (reader(1, 8), at(1, 0)),
        ),
        // Straight before a CRLF: only the second CR belongs to the line ending.
        (
            "show 1\r\r\n",
            6,
            (reader(1, 7), at(0, 6)),
            (reader(1, 8), at(1, 0)),
        ),
    ] {
        let map = map(source);
        for (offset, (reader, editor)) in [(cr, before), (cr + 1, after)] {
            assert_eq!(map.reader_position(offset), Some(reader), "{source:?}");
            assert_eq!(map.editor_position(offset), Some(editor), "{source:?}");
        }
    }
}

#[test]
fn only_the_last_cr_before_a_line_feed_belongs_to_the_line_ending() {
    let map = map("show 1\r\r\n");
    assert_eq!(map.reader_position(8), Some(reader(1, 8)));
    assert_eq!(map.editor_position(8), Some(at(1, 0)));
}

#[test]
fn no_position_is_past_the_content_of_its_line() {
    for source in [CRLF, NESTED, "\u{feff}\r\n", "\u{feff}note\r\r\n\r\n\r"] {
        let map = map(source);
        // Line lengths worked out separately from the prototype's own tables.
        let reader_lengths: Vec<usize> = source
            .trim_start_matches('\u{feff}')
            .lines()
            .map(|line| line.chars().count())
            .collect();
        let editor_lengths: Vec<usize> = source
            .replace("\r\n", "\n")
            .split(['\n', '\r'])
            .map(|line| line.encode_utf16().count())
            .collect();
        for offset in (0..=source.len()).filter(|&offset| source.is_char_boundary(offset)) {
            let reader = map.reader_position(offset).unwrap();
            // The empty row after a final line ending has no ViLok line.
            let length = reader_lengths.get(reader.line - 1).copied().unwrap_or(0);
            assert!(reader.column <= length + 1, "{source:?} {offset}");
            let editor = map.editor_position(offset).unwrap();
            assert!(
                editor.character <= editor_lengths[editor.line],
                "{source:?} {offset}"
            );
        }
    }
}

#[test]
fn the_existing_source_limit_is_reused() {
    let budgets = Budgets {
        source_bytes: 6,
        ..Budgets::default()
    };
    assert!(CheckedMap::new("show 1", &budgets).is_ok());
    let expected = engine::check_with_budgets("show 12", &budgets)
        .err()
        .unwrap();
    assert!(matches!(
        CheckedMap::new("show 12", &budgets),
        Err(MapError::Rejected { message, place: Place::Unlocated }) if message == expected
    ));
}

#[test]
fn the_live_checker_agrees_with_every_example_line() {
    let mut compared = 0;
    for (name, source) in accepted_examples() {
        let checked = checked(&source);
        // Every line with a statement is mapped, and nothing else is.
        let expected = source
            .lines()
            .filter(|line| {
                let first = line
                    .trim_start_matches('\u{feff}')
                    .split_whitespace()
                    .next();
                first.is_some_and(|word| word != "note")
            })
            .count();
        assert_eq!(checked.instructions.len(), expected, "{name}");
        for instruction in &checked.instructions {
            // The checker splits lines into words before anything else, so an
            // unclosed quote placed at a span must be reported on its line.
            let SourceSpan { start, end } = instruction.span;
            let broken = format!("{}\"{}", &source[..start], &source[end..]);
            let message = engine::check(&broken).err().unwrap();
            let wanted = format!("Line {}: Close the text", instruction.line);
            assert!(message.starts_with(&wanted), "{name}: {message}");
            compared += 1;
        }
    }
    assert!(compared > 300, "only {compared} lines compared");
}

#[test]
fn programs_rebuilt_from_word_spans_still_behave_the_same() {
    for (name, source) in accepted_examples()
        .into_iter()
        .chain([("nested fixture".to_string(), NESTED.to_string())])
    {
        let checked = checked(&source);
        let mut rebuilt = String::new();
        for instruction in &checked.instructions {
            for word in &instruction.words {
                rebuilt.push_str(checked.map.slice(*word).unwrap());
                rebuilt.push_str(" \t ");
            }
            rebuilt.push('\n');
        }
        assert!(engine::check(&rebuilt).is_ok(), "{name}");
        let (before, after) = (run(&source), run(&rebuilt));
        assert_eq!(before.0, after.0, "{name}");
        assert_eq!(before.1.is_ok(), after.1.is_ok(), "{name}");
    }
}
