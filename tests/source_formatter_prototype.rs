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
    let once = vilok::source_formatter_prototype::format_source(lf, &Default::default()).unwrap();
    let twice =
        vilok::source_formatter_prototype::format_source(&once, &Default::default()).unwrap();
    assert_eq!(once, twice, "repeated formatting must not add blank lines");

    let crlf = "set x to 1\r\nshow x\r\n";
    let norm = vilok::source_formatter_prototype::format_source(crlf, &Default::default()).unwrap();
    let norm_twice =
        vilok::source_formatter_prototype::format_source(&norm, &Default::default()).unwrap();
    assert_eq!(norm, norm_twice);
    assert!(!norm.contains("\r\n"));
}

#[test]
fn format_preserves_nested_branches_and_comments() {
    let src = "# top comment\nwhen x > 0\n  # inner comment\n  show x\n";
    let out = vilok::source_formatter_prototype::format_source(src, &Default::default()).unwrap();
    assert!(out.contains("# top comment"));
    assert!(out.contains("# inner comment"));
    assert!(out.contains("when x > 0"));
    assert!(out.contains("show x"));
}
