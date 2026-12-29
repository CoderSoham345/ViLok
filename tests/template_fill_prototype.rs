#![forbid(unsafe_code)]

#[path = "../src/template_fill_prototype.rs"]
mod template_fill_prototype;

use std::collections::BTreeMap;
use template_fill_prototype::{TemplateErrorKind, TemplateLimits, fill_template};

fn lim() -> TemplateLimits {
    TemplateLimits {
        max_input_bytes: 128,
        max_output_bytes: 128,
        max_placeholders: 8,
    }
}

#[test]
fn fills_template_single_pass_with_escaped_braces() {
    let mut vals = BTreeMap::new();
    vals.insert("name".into(), "Soham".into());
    vals.insert("raw".into(), "{{name}}".into());
    let res = fill_template(
        r"Hello, {{name}}! Escaped: \{\{ok}} Literal: {{raw}}",
        &vals,
        lim(),
    )
    .unwrap();
    assert_eq!(res, "Hello, Soham! Escaped: {{ok}} Literal: {{name}}");
}

#[test]
fn reports_clear_diagnostics_for_invalid_templates() {
    let vals = BTreeMap::new();
    let u = fill_template("Hello {{name", &vals, lim()).unwrap_err();
    assert_eq!(u.kind, TemplateErrorKind::UnclosedPlaceholder);
    assert!(!u.is_uncatchable());
    let e = fill_template("Hello {{}}", &vals, lim()).unwrap_err();
    assert_eq!(e.kind, TemplateErrorKind::EmptyPlaceholder);
    assert!(!e.is_uncatchable());
    let m = fill_template("Hello {{missing}}", &vals, lim()).unwrap_err();
    assert_eq!(m.kind, TemplateErrorKind::MissingKey);
    assert!(!m.is_uncatchable());
}

#[test]
fn enforces_host_limits_atomically_and_uncatchably() {
    let vals = BTreeMap::from([("a".into(), "12345".into())]);
    let inp = fill_template(
        "{{a}}",
        &vals,
        TemplateLimits {
            max_input_bytes: 2,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(inp.kind, TemplateErrorKind::InputLimitExceeded);
    assert!(inp.is_uncatchable());
    let out = fill_template(
        "{{a}}",
        &vals,
        TemplateLimits {
            max_output_bytes: 4,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(out.kind, TemplateErrorKind::OutputLimitExceeded);
    assert!(out.is_uncatchable());
    let ph = fill_template(
        "{{a}}{{a}}",
        &vals,
        TemplateLimits {
            max_placeholders: 1,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(ph.kind, TemplateErrorKind::PlaceholderLimitExceeded);
    assert!(ph.is_uncatchable());
}
