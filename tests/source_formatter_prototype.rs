#![forbid(unsafe_code)]

#[path = "../src/source_formatter_prototype.rs"]
mod source_formatter_prototype;

use source_formatter_prototype::format_source;

#[test]
fn normalizes_indentation_and_spacing_preserving_literals_and_comments() {
    let input = "note   keep   this   comment\ncount from 1 to 2 as n\n      show   \"hello   world\"\n   end count";
    let formatted = format_source(input).unwrap();
    let expected =
        "note   keep   this   comment\ncount from 1 to 2 as n\n  show \"hello   world\"\nend count";
    assert_eq!(formatted, expected);
}

#[test]
fn formatting_is_idempotent() {
    let input = "count from 1 to 2 as n\n      show   \"a   b\"\n   end count";
    let once = format_source(input).unwrap();
    let twice = format_source(&once).unwrap();
    assert_eq!(once, twice);
}

#[test]
fn rejects_invalid_source_without_partial_output() {
    let invalid = "choose x when 1";
    let err = format_source(invalid).unwrap_err();
    assert!(err.contains("invalid source"), "got: {err}");
}

#[test]
fn format_is_idempotent_with_lf_crlf_and_trailing_newline() {
    let lf = "show \"hi\"\n";
    let once = source_formatter_prototype::format_source(lf).unwrap();
    let twice = source_formatter_prototype::format_source(&once).unwrap();
    assert_eq!(once, twice, "repeated formatting must not add blank lines");

    let crlf = "set x to 1\r\nshow x\r\n";
    let norm = source_formatter_prototype::format_source(crlf).unwrap();
    let norm_twice = source_formatter_prototype::format_source(&norm).unwrap();
    assert_eq!(norm, norm_twice);
    assert!(!norm.contains("\r\n"));
}

#[test]
fn format_preserves_nested_branches_and_comments() {
    let src = "set x to 1\nnote top comment\nif x is more than 0\n  note inner comment\n  show x\nend if\n";
    let out = source_formatter_prototype::format_source(src).unwrap();
    assert!(out.contains("note top comment"));
    assert!(out.contains("note inner comment"));
    assert!(out.contains("if x is more than 0"));
    assert!(out.contains("show x"));
}

#[test]
fn preserves_trailing_comment_whitespace() {
    let input = "note keep trailing spaces   \n";
    let formatted = format_source(input).unwrap();
    assert_eq!(formatted, "note keep trailing spaces   \n");
}

#[test]
fn indents_nested_otherwise_and_otherwise_if_blocks() {
    let input = "\
set a to yes
set b to no
if a
show 1
otherwise if b
show 2
otherwise
show 3
end if
";
    let expected = "\
set a to yes
set b to no
if a
  show 1
otherwise if b
  show 2
otherwise
  show 3
end if
";
    assert_eq!(format_source(input).unwrap(), expected);
}

#[test]
fn rejects_output_exceeding_max_format_bytes() {
    let mut input = String::new();
    for _ in 0..30 {
        input.push_str("if yes\n");
    }
    // Deeply nested lines expand substantially when indented, pushing output past 64 KiB.
    for _ in 0..1200 {
        input.push_str("show 1\n");
    }
    for _ in 0..30 {
        input.push_str("end if\n");
    }
    let err = format_source(&input).unwrap_err();
    assert!(err.contains("exceeds limit"));
}
