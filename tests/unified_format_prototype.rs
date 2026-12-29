#![forbid(unsafe_code)]

#[path = "../src/unified_format_prototype.rs"]
mod unified_format_prototype;

use std::collections::BTreeMap;
use unified_format_prototype::{FormatErrorKind, FormatLimits, FormatValue, format_unified};

fn lim() -> FormatLimits {
    FormatLimits {
        max_input_bytes: 256,
        max_output_bytes: 256,
        max_placeholders: 8,
        max_padding_width: 16,
        max_steps: 256,
    }
}

#[test]
fn formats_currency_unicode_padding_and_escaped_braces() {
    let mut vals = BTreeMap::new();
    vals.insert("item".into(), FormatValue::Text("Chai".into()));
    vals.insert(
        "price".into(),
        FormatValue::Decimal {
            scaled: 12345,
            scale: 3,
        },
    );
    vals.insert("raw".into(), FormatValue::Text("{{item}}".into()));
    vals.insert("qty".into(), FormatValue::Int(2));
    vals.insert("ok".into(), FormatValue::Bool(true));
    let out = format_unified(
        r"{{item:<6}} | ₹{{price:2}} | x{{qty:>2}} | {{ok:^5}} | \{\{lit}} | {{raw}}",
        &vals,
        true,
        true,
        lim(),
    )
    .unwrap();
    assert_eq!(out, "Chai   | ₹12.35 | x 2 | true  | {{lit}} | {{item}}");
}

#[test]
fn validates_placeholders_options_and_type_mismatches() {
    let vals = BTreeMap::from([
        ("a".into(), FormatValue::Text("hi".into())),
        ("b".into(), FormatValue::Int(1)),
    ]);
    assert_eq!(
        format_unified("{{a", &vals, false, false, lim())
            .unwrap_err()
            .kind,
        FormatErrorKind::UnclosedPlaceholder
    );
    assert_eq!(
        format_unified("{{}}", &vals, false, false, lim())
            .unwrap_err()
            .kind,
        FormatErrorKind::EmptyPlaceholder
    );
    assert_eq!(
        format_unified("{{missing}}", &vals, false, false, lim())
            .unwrap_err()
            .kind,
        FormatErrorKind::MissingKey
    );
    assert_eq!(
        format_unified("{{a}} {{a}}", &vals, false, true, lim())
            .unwrap_err()
            .kind,
        FormatErrorKind::DuplicatePlaceholder
    );
    assert_eq!(
        format_unified("{{a}}", &vals, true, false, lim())
            .unwrap_err()
            .kind,
        FormatErrorKind::UnrecognizedKey
    );
    assert_eq!(
        format_unified("{{a:xyz}}", &vals, false, false, lim())
            .unwrap_err()
            .kind,
        FormatErrorKind::UnsupportedOption
    );
    assert_eq!(
        format_unified("{{a:<bad}}", &vals, false, false, lim())
            .unwrap_err()
            .kind,
        FormatErrorKind::InvalidWidth
    );
    assert_eq!(
        format_unified("{{a:2}}", &vals, false, false, lim())
            .unwrap_err()
            .kind,
        FormatErrorKind::TypeMismatch
    );
    let ov = BTreeMap::from([(
        "x".into(),
        FormatValue::Decimal {
            scaled: 1,
            scale: 0,
        },
    )]);
    assert_eq!(
        format_unified("{{x:100}}", &ov, false, false, lim())
            .unwrap_err()
            .kind,
        FormatErrorKind::InvalidPrecision
    );
}

#[test]
fn enforces_preallocation_limits_atomically() {
    let vals = BTreeMap::from([("a".into(), FormatValue::Text("12345".into()))]);
    let e_in = format_unified(
        "{{a}}",
        &vals,
        false,
        false,
        FormatLimits {
            max_input_bytes: 2,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(e_in.kind, FormatErrorKind::InputLimitExceeded);
    assert!(e_in.is_uncatchable());
    let e_out = format_unified(
        "{{a}}",
        &vals,
        false,
        false,
        FormatLimits {
            max_output_bytes: 4,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(e_out.kind, FormatErrorKind::OutputLimitExceeded);
    assert!(e_out.is_uncatchable());
    let e_ph = format_unified(
        "{{a}}{{a}}",
        &vals,
        false,
        false,
        FormatLimits {
            max_placeholders: 1,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(e_ph.kind, FormatErrorKind::PlaceholderLimitExceeded);
    assert!(e_ph.is_uncatchable());
    let e_pad = format_unified(
        "{{a:<20}}",
        &vals,
        false,
        false,
        FormatLimits {
            max_padding_width: 10,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(e_pad.kind, FormatErrorKind::PaddingLimitExceeded);
    assert!(e_pad.is_uncatchable());
    let e_step = format_unified(
        "abcdef",
        &vals,
        false,
        false,
        FormatLimits {
            max_steps: 2,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(e_step.kind, FormatErrorKind::StepLimitExceeded);
    assert!(e_step.is_uncatchable());
}

#[test]
fn rounds_once_ties_away_from_zero_across_places() {
    let vals = BTreeMap::from([
        (
            "a".into(),
            FormatValue::Decimal {
                scaled: 145,
                scale: 2,
            },
        ),
        (
            "b".into(),
            FormatValue::Decimal {
                scaled: -145,
                scale: 2,
            },
        ),
        (
            "c".into(),
            FormatValue::Decimal {
                scaled: 12349,
                scale: 4,
            },
        ),
    ]);
    assert_eq!(
        format_unified(
            "{{a:0}}|{{b:0}}|{{a:1}}|{{c:2}}|{{c:3}}",
            &vals,
            false,
            false,
            lim()
        )
        .unwrap(),
        "1|-1|1.5|1.23|1.235"
    );
}

#[test]
fn checks_output_bounds_before_padding_allocation() {
    let vals = BTreeMap::from([("a".into(), FormatValue::Text("hi".into()))]);
    let e = format_unified(
        "{{a:<10}}",
        &vals,
        false,
        false,
        FormatLimits {
            max_output_bytes: 5,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(e.kind, FormatErrorKind::OutputLimitExceeded);
    assert!(e.is_uncatchable());
}
