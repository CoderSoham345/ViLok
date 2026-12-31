#![forbid(unsafe_code)]
use std::process::Command;

const PATTERN_EXAMPLE: &str = include_str!("../docs/design/candidate/pattern_filter_example.vilok");
const URI_EXAMPLE: &str = include_str!("../docs/design/candidate/uri_query_example.vilok");
const MARKUP_EXAMPLE: &str = include_str!("../docs/design/candidate/markup_catalog_example.vilok");

#[test]
fn candidate_pattern_matching_feature_gate_and_parity() {
    let native = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .args(["run", "docs/design/candidate/pattern_filter_example.vilok"])
        .output()
        .unwrap();
    let web = vilok::web::play::run(PATTERN_EXAMPLE, "", 4096);
    if cfg!(feature = "candidate-pattern-matching") {
        assert!(
            native.status.success(),
            "{}",
            String::from_utf8_lossy(&native.stderr)
        );
        assert!(web.ok, "{}", web.message);
        let expected =
            b"yes\n19\n2\nE105\nE208\nWARN user=XX code=EXX code=EXX\ninvalid pattern caught\n";
        assert_eq!(native.stdout, expected);
        assert_eq!(web.output, expected);
    } else {
        assert!(!native.status.success());
        assert!(native.stdout.is_empty());
        assert!(!web.ok);
        assert!(web.output.is_empty());
    }
}

#[test]
fn candidate_uri_utils_feature_gate_and_parity() {
    let native = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .args(["run", "docs/design/candidate/uri_query_example.vilok"])
        .output()
        .unwrap();
    let web = vilok::web::play::run(URI_EXAMPLE, "", 4096);
    if cfg!(feature = "candidate-uri-utils") {
        assert!(
            native.status.success(),
            "{}",
            String::from_utf8_lossy(&native.stderr)
        );
        assert!(web.ok, "{}", web.message);
        let mut expected = b"tag=vilok&q=caf%C3%A9%20tea&tag=safe\n".to_vec();
        expected.extend_from_slice(b"https:");
        expected.extend_from_slice(
            b"//example.invalid/search?tag=vilok&q=caf%C3%A9%20tea&tag=safe#results\n",
        );
        expected.extend_from_slice(b"https\nexample.invalid\n/search\nresults\nq\ncaf\xC3\xA9 tea\ntag\ninvalid encoding caught\n");
        assert_eq!(native.stdout, expected);
        assert_eq!(web.output, expected);
    } else {
        assert!(!native.status.success());
        assert!(native.stdout.is_empty());
        assert!(!web.ok);
        assert!(web.output.is_empty());
    }
}

#[test]
fn candidate_markup_data_feature_gate_and_parity() {
    let native = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .args(["run", "docs/design/candidate/markup_catalog_example.vilok"])
        .output()
        .unwrap();
    let web = vilok::web::play::run(MARKUP_EXAMPLE, "", 4096);
    if cfg!(feature = "candidate-markup-data") {
        assert!(
            native.status.success(),
            "{}",
            String::from_utf8_lossy(&native.stderr)
        );
        assert!(web.ok, "{}", web.message);
        let expected = b"catalog\n2\nTea & Chai\nCoffee\na1\n20\ndtd rejected\n";
        assert_eq!(native.stdout, expected);
        assert_eq!(web.output, expected);
    } else {
        assert!(!native.status.success());
        assert!(native.stdout.is_empty());
        assert!(!web.ok);
        assert!(web.output.is_empty());
    }
}

#[cfg(feature = "candidate-pattern-matching")]
#[test]
fn repeated_search_work_is_cumulative_and_refusal_cannot_be_caught() {
    // Each individual no-match search completes under the candidate call cap.
    let data = "a".repeat(120);
    for expression in [
        r#"library pattern.find using data, "*z""#,
        r#"library pattern.count using data, "*z""#,
        r#"library pattern.extract using data, "*z""#,
        r#"library pattern.replace using data, "*z", "X""#,
    ] {
        let once = format!(
            r#"set data to "{data}"
set result to {expression}
show "done""#
        );
        assert!(vilok::web::play::run(&once, "", 4096).ok, "{expression}");
        let program = format!(
            r#"set data to "{data}"
try
repeat 200 times
set result to {expression}
end repeat
otherwise
show "caught"
end try
show "done""#
        );
        let result = vilok::web::play::run(&program, "", 4096);
        assert!(!result.ok, "{expression}: {}", result.message);
        assert!(
            result.output.is_empty(),
            "{expression}: {:?}",
            result.output
        );
        assert!(
            result.message.contains("steps")
                || result.message.contains("work")
                || result.message.contains("iteration"),
            "{}",
            result.message
        );
        // A fresh execution resets the shared run work budget.
        assert!(vilok::web::play::run(&once, "", 4096).ok);
    }
}

#[cfg(feature = "candidate-markup-data")]
#[test]
fn repeated_markup_parser_and_traversal_work_is_cumulative() {
    let data = format!(
        "<catalog>{}</catalog>",
        "<item id='a'>tea</item>".repeat(100)
    );
    for expression in [
        r#"library markup.count_elements using data, "missing""#,
        r#"library markup.extract_attrs using data, "item", "missing""#,
        r#"library markup.extract_children_text using data, "catalog", "missing""#,
    ] {
        let once = format!(
            r#"set data to "{data}"
set result to {expression}
show "done""#
        );
        assert!(vilok::web::play::run(&once, "", 4096).ok, "{expression}");
        let program = format!(
            r#"set data to "{data}"
try
repeat 500 times
set result to {expression}
end repeat
otherwise
show "caught"
end try
show "done""#
        );
        let result = vilok::web::play::run(&program, "", 4096);
        assert!(!result.ok, "{expression}: {}", result.message);
        assert!(
            result.output.is_empty(),
            "{expression}: {:?}",
            result.output
        );
        assert!(
            result.message.contains("steps")
                || result.message.contains("work")
                || result.message.contains("iteration"),
            "{}",
            result.message
        );
        assert!(vilok::web::play::run(&once, "", 4096).ok);
    }
}
