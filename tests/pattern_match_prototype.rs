#![forbid(unsafe_code)]

#[path = "../src/pattern_match_prototype.rs"]
mod pattern_match_prototype;

use pattern_match_prototype::{MatchErrorKind, MatchLimits, matches_pattern};
use vilok::engine::check;

fn default_limits() -> MatchLimits {
    MatchLimits {
        max_pattern_chars: 128,
        max_text_chars: 128,
        max_steps: 1024,
    }
}

#[test]
fn empty_text_and_empty_patterns() {
    let l = default_limits();
    assert!(matches_pattern("", "", l).unwrap());
    assert!(matches_pattern("", "*", l).unwrap());
    assert!(matches_pattern("", "***", l).unwrap());
    assert!(!matches_pattern("", "?", l).unwrap());
    assert!(!matches_pattern("a", "", l).unwrap());
}

#[test]
fn unicode_scalar_matching() {
    let l = default_limits();
    assert!(matches_pattern("नमस्ते", "न?स्*", l).unwrap());
    assert!(matches_pattern("café", "caf?", l).unwrap());
    assert!(!matches_pattern("café", "caf??", l).unwrap());
    assert!(matches_pattern("🚀✨", "?*", l).unwrap());
}

#[test]
fn wildcard_and_source_text_operations_share_exact_scalar_boundaries() {
    let limits = default_limits();
    let samples = ["café", "e\u{301}", "বাংলা", "🚀✨"];
    for sample in samples {
        let source = format!("show length of \"{sample}\"");
        let program = check(&source).unwrap();
        let mut output = Vec::new();
        program.run(&mut &b""[..], &mut output).unwrap();
        let length: usize = String::from_utf8(output).unwrap().trim().parse().unwrap();
        assert_eq!(length, sample.chars().count());

        let exact_pattern = "?".repeat(length);
        assert!(matches_pattern(sample, &exact_pattern, limits).unwrap());
        assert!(
            !matches_pattern(sample, &format!("{exact_pattern}?"), limits).unwrap(),
            "one extra wildcard must not match {sample:?}"
        );
    }

    let exact_source = "set composed to \"é\"\n\
set decomposed to \"é\"\n\
show length of composed\n\
show length of decomposed\n\
show position of \"é\" in decomposed\n\
if composed is decomposed\n\
show \"same\"\n\
otherwise\n\
show \"different\"\n\
end if";
    let program = check(exact_source).unwrap();
    let mut output = Vec::new();
    program.run(&mut &b""[..], &mut output).unwrap();
    assert_eq!(String::from_utf8(output).unwrap(), "1\n2\n0\ndifferent\n");
    assert!(matches_pattern("é", "?", limits).unwrap());
    assert!(!matches_pattern("e\u{301}", "?", limits).unwrap());
    assert!(matches_pattern("e\u{301}", "??", limits).unwrap());
}

#[test]
fn escaped_tokens_and_invalid_escape_diagnostics() {
    let l = default_limits();
    assert!(matches_pattern("a*b?c\\d", r"a\*b\?c\\d", l).unwrap());
    assert!(!matches_pattern("axb", r"a\*b", l).unwrap());
    assert_eq!(
        matches_pattern("abc", r"abc\", l).unwrap_err().kind,
        MatchErrorKind::TrailingEscape
    );
    assert_eq!(
        matches_pattern("abc", r"a\nb", l).unwrap_err().kind,
        MatchErrorKind::UnknownEscape
    );
}

#[test]
fn long_star_patterns_are_deterministic_and_bounded() {
    let l = default_limits();
    let pat = "*".repeat(40) + "z";
    assert!(!matches_pattern(&"a".repeat(40), &pat, l).unwrap());
    assert!(matches_pattern(&("a".repeat(40) + "z"), &pat, l).unwrap());
}

#[test]
fn enforces_uncatchable_host_selected_limits() {
    let ep = matches_pattern(
        "a",
        "abcdef",
        MatchLimits {
            max_pattern_chars: 3,
            max_text_chars: 10,
            max_steps: 100,
        },
    )
    .unwrap_err();
    assert_eq!(ep.kind, MatchErrorKind::PatternLimitExceeded);
    assert!(ep.is_uncatchable());
    let et = matches_pattern(
        "abcdef",
        "a*",
        MatchLimits {
            max_pattern_chars: 10,
            max_text_chars: 3,
            max_steps: 100,
        },
    )
    .unwrap_err();
    assert_eq!(et.kind, MatchErrorKind::TextLimitExceeded);
    assert!(et.is_uncatchable());
    let es = matches_pattern(
        "abcdef",
        "*f",
        MatchLimits {
            max_pattern_chars: 10,
            max_text_chars: 10,
            max_steps: 2,
        },
    )
    .unwrap_err();
    assert_eq!(es.kind, MatchErrorKind::StepLimitExceeded);
    assert!(es.is_uncatchable());
}

#[test]
fn extended_classes_find_count_extract_replace_and_bounds() {
    use pattern_match_prototype::{
        ExtendedMatchErrorKind, ExtendedMatchLimits, count_pattern_matches,
        extract_pattern_matches, find_first_match, matches_extended_pattern,
        replace_pattern_matches,
    };
    let limits = ExtendedMatchLimits::default();
    assert!(matches_extended_pattern("ERR-404", "ERR-[0-9][0-9][0-9]", limits).unwrap());
    assert!(!matches_extended_pattern("ERR-40a", "ERR-[0-9][0-9][0-9]", limits).unwrap());
    assert!(matches_extended_pattern("x", "[^0-9]", limits).unwrap());
    assert!(!matches_extended_pattern("5", "[^0-9]", limits).unwrap());
    assert!(matches_extended_pattern("a[b]c", r"a\[b\]c", limits).unwrap());

    // One-based Unicode scalar position convention.
    assert_eq!(
        find_first_match("café 42", "[0-9][0-9]", limits).unwrap(),
        6
    );
    assert_eq!(find_first_match("café", "[0-9]", limits).unwrap(), 0);
    assert_eq!(find_first_match("abc", "", limits).unwrap(), 1);

    // Non-overlapping leftmost counts and extraction.
    assert_eq!(
        count_pattern_matches("a1 b22 c3", "[0-9]", limits).unwrap(),
        4
    );
    assert_eq!(
        extract_pattern_matches("a1 b22 c3", "[a-z][0-9]", limits).unwrap(),
        vec!["a1".to_owned(), "b2".to_owned(), "c3".to_owned()]
    );
    assert_eq!(
        replace_pattern_matches("id=12, code=34", "[0-9][0-9]", "XX", limits).unwrap(),
        "id=XX, code=XX"
    );

    // Empty match advances by 1 scalar without looping.
    assert_eq!(count_pattern_matches("ab", "", limits).unwrap(), 3);

    // Invalid class diagnostics.
    assert_eq!(
        matches_extended_pattern("a", "[abc", limits)
            .unwrap_err()
            .kind,
        ExtendedMatchErrorKind::UnclosedClass
    );
    assert_eq!(
        matches_extended_pattern("a", "[]", limits)
            .unwrap_err()
            .kind,
        ExtendedMatchErrorKind::EmptyClass
    );
    assert_eq!(
        matches_extended_pattern("a", "[z-a]", limits)
            .unwrap_err()
            .kind,
        ExtendedMatchErrorKind::InvalidClassRange
    );
    assert_eq!(
        matches_extended_pattern("a", "[[a]]", limits)
            .unwrap_err()
            .kind,
        ExtendedMatchErrorKind::NestedClass
    );

    // Bounded class size and output growth are uncatchable.
    let tight = ExtendedMatchLimits {
        max_class_items: 2,
        max_output_bytes: 4,
        ..limits
    };
    assert!(
        matches_extended_pattern("a", "[abc]", tight)
            .unwrap_err()
            .is_uncatchable()
    );
    assert!(
        replace_pattern_matches("11", "[0-9]", "XXXX", tight)
            .unwrap_err()
            .is_uncatchable()
    );
}

#[test]
fn extended_meter_records_search_and_refused_output_work() {
    use pattern_match_prototype::{
        ExtendedMatchLimits, count_pattern_matches_metered, extract_pattern_matches_metered,
        find_all_matches, find_first_match_metered, replace_pattern_matches_metered,
    };
    let limits = ExtendedMatchLimits::default();
    assert_eq!(find_all_matches("a9 b8", "[0-9]", limits).unwrap().len(), 2);
    let data = "a".repeat(50);
    let mut steps = 0;
    assert_eq!(
        find_first_match_metered(&data, "*z", limits, &mut steps).unwrap(),
        0
    );
    assert!(steps > data.len());
    let mut used = 0;
    assert_eq!(
        count_pattern_matches_metered(&data, "*z", limits, &mut used).unwrap(),
        0
    );
    assert!(used > data.len());
    let mut used = 0;
    let found = extract_pattern_matches_metered(&data, "*z", limits, &mut used).unwrap();
    assert!(found.is_empty() && used > data.len());
    let mut used = 0;
    let tight = ExtendedMatchLimits {
        max_output_bytes: 2,
        ..limits
    };
    assert!(
        replace_pattern_matches_metered("aa", "a", "long", tight, &mut used)
            .unwrap_err()
            .is_uncatchable()
    );
    assert!(used > 0);
}
