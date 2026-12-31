#![forbid(unsafe_code)]
//! Catalog 1.1.0: the eight extension calls that are on in every build with
//! the pure library enabled. The sixteen that repeat existing wording stay behind
//! `candidate-library-extended`.
use std::process::Command;

const SOURCE: &str = include_str!("../docs/design/library-approved-extra.vilok");
const EXPECTED: &[u8] =
    b"-18\n120\n2598960\n336\n24\n4\n4.5714285714\ndesserts\nfactorial too large\n";

fn run(source: &str) -> vilok::web::play::PlayResult {
    vilok::web::play::run(source, "", 4096)
}

#[test]
fn example_matches_natively_and_in_the_playground() {
    let native = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .args(["run", "docs/design/library-approved-extra.vilok"])
        .output()
        .unwrap();
    let web = run(SOURCE);
    if cfg!(feature = "candidate-library") {
        assert!(
            native.status.success(),
            "{}",
            String::from_utf8_lossy(&native.stderr)
        );
        assert!(web.ok, "{}", web.message);
        assert_eq!(native.stdout, EXPECTED);
        assert_eq!(web.output, EXPECTED);
    } else {
        // With the pure library opted out, nothing runs.
        assert!(!native.status.success());
        assert!(native.stdout.is_empty());
        assert!(!web.ok);
        assert!(web.output.is_empty());
    }
}

#[test]
#[cfg(feature = "candidate-library")]
fn repeated_wording_needs_the_opt_in() {
    for call in [
        "math.absolute using -3",
        "math.floor using 1.5",
        "math.ceiling using 1.5",
        "math.minimum using 3, 5",
        "math.maximum using 3, 5",
        "math.power using 2, 3",
        "math.square_root using 2, 4",
        "stats.sum using numbers",
        "stats.mean using numbers",
        "stats.minimum using numbers",
        "stats.maximum using numbers",
        "text.repeat using \"ab\", 3",
        "text.count using \"banana\", \"an\"",
        "text.replace using \"a.b\", \".\", \"-\"",
        "text.split using \"a,b\", \",\"",
        "text.join using words, \"+\"",
    ] {
        let source = format!(
            "set numbers to list of 1, 2\nset words to list of \"a\", \"b\"\nshow \"before\"\nshow library {call}"
        );
        let result = run(&source);
        assert_eq!(
            result.ok,
            cfg!(feature = "candidate-library-extended"),
            "{source}\n{}",
            result.message
        );
        if !result.ok {
            // Unknown at check time: no step runs.
            assert!(result.output.is_empty(), "{source}");
            assert!(
                result.message.contains("catalog 1.1.0"),
                "{}",
                result.message
            );
        }
    }
}

#[test]
#[cfg(feature = "candidate-library")]
fn wrong_kinds_and_arity_fail_before_any_step_runs() {
    for source in [
        "show \"before\"\nset x to library math.truncate using \"1.5\"",
        "show \"before\"\nset x to library math.factorial using 1, 2",
        "show \"before\"\nset x to library math.combinations using 5",
        "show \"before\"\nset x to library stats.product using 5",
        "show \"before\"\nset words to list of \"a\"\nset x to library stats.variance using words",
        "show \"before\"\nset x to library text.reverse using 5",
    ] {
        let result = run(source);
        assert!(!result.ok, "{source}");
        assert!(result.output.is_empty(), "{source}");
    }
}

#[test]
#[cfg(feature = "candidate-library")]
fn data_errors_are_catchable() {
    let source = r#"set one to list of 5
try
    set x to library stats.sample_variance using one
otherwise
    show "needs two"
end try
remove item 1 from one
try
    set x to library stats.variance using one
otherwise
    show "empty"
end try
set none to library stats.product using one
show none
try
    set x to library math.permutations using 2, 3
otherwise
    show "k above n"
end try
try
    set x to library math.factorial using 1.5
otherwise
    show "not whole"
end try"#;
    let result = run(source);
    assert!(result.ok, "{}", result.message);
    assert_eq!(
        result.output,
        b"needs two\nempty\n1\nk above n\nnot whole\n"
    );
}

#[test]
#[cfg(feature = "candidate-library")]
fn work_limits_stop_the_run_even_inside_try() {
    let exhausted = r#"set values to list of 1, 2, 3, 4, 5, 6, 7, 8
try
    repeat 1000000 times
        set x to library stats.variance using values
    end repeat
otherwise
    show "caught"
end try
show "finished""#;
    let result = run(exhausted);
    assert!(!result.ok, "{}", result.message);
    assert!(result.output.is_empty());
}
