#![forbid(unsafe_code)]
//! Candidate catalog 1.1.0: `math.*`, `stats.*` and the added `text.*` calls.
//! Eight are on whenever the pure library is enabled (see `library_approved_extra_source.rs`);
//! this example also uses the sixteen that stay behind the opt-in.
//! Runs in CI through `cargo test --locked --all-features`; ordinary builds
//! must keep rejecting the opt-in names before any step runs.
use std::process::Command;

const SOURCE: &str = include_str!("../docs/design/library-extension-source.vilok");
const EXPECTED: &[u8] = b"18
19
2.25
1.4142
2598960
336
493
82.1666666667
61
\
157.8055555556
12.56
3
tea + milk + sugar
desserts
a / b / c
2
=-=-=-=-=-
\
no real square root
";

fn run(source: &str) -> vilok::web::play::PlayResult {
    vilok::web::play::run(source, "", 4096)
}

#[test]
fn example_matches_natively_and_in_the_playground_or_is_rejected() {
    let native = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .args(["run", "docs/design/library-extension-source.vilok"])
        .output()
        .unwrap();
    let web = run(SOURCE);
    if cfg!(feature = "candidate-library-extended") {
        assert!(
            native.status.success(),
            "{}",
            String::from_utf8_lossy(&native.stderr)
        );
        assert!(web.ok, "{}", web.message);
        assert_eq!(native.stdout, EXPECTED);
        assert_eq!(web.output, EXPECTED);
    } else {
        // Without the opt-in the names are unknown at check time: no output.
        assert!(!native.status.success());
        assert!(native.stdout.is_empty());
        assert!(!web.ok);
        assert!(web.output.is_empty());
        if cfg!(feature = "candidate-library") {
            assert!(web.message.contains("catalog 1.2.0"), "{}", web.message);
        }
    }
}

#[test]
#[cfg(feature = "candidate-library-extended")]
fn wrong_kinds_and_arity_fail_before_any_step_runs() {
    for source in [
        "show \"before\"\nset x to library math.floor using \"1.5\"",
        "show \"before\"\nset x to library math.power using 1",
        "show \"before\"\nset x to library math.clamp using 5, 0, 10",
        "show \"before\"\nset x to library stats.histogram using 1, 2",
        "show \"before\"\nset x to library text.words using \"a b\"",
        "show \"before\"\nset words to list of \"a\"\nset x to library stats.sum using words",
        "show \"before\"\nset x to library stats.mean using 5",
        "show \"before\"\nset x to library text.repeat using 3, \"a\"",
        "show \"before\"\nset numbers to list of 1, 2\nset x to library text.join using numbers, \",\"",
        #[cfg(not(feature = "candidate-whole-number-library"))]
        "show \"before\"\nset x to library math.sign using 1",
        "show \"before\"\nset x to library stats.median using 1",
    ] {
        let result = run(source);
        assert!(!result.ok, "{source}");
        assert!(result.output.is_empty(), "{source}");
    }
}

#[test]
#[cfg(feature = "candidate-library-extended")]
fn data_errors_are_catchable_and_leave_inputs_unchanged() {
    let source = r#"set empty_scores to list of 1
remove item 1 from empty_scores
try
    set x to library stats.mean using empty_scores
otherwise
    show "empty"
end try
try
    set x to library math.square_root using -4, 2
otherwise
    show "negative"
end try
try
    set x to library math.power using 2, 63
otherwise
    show "too large"
end try
set data to list of 5, 25
try
    set x to library math.factorial using 21
otherwise
    show "factorial too large"
end try
show length of data
try
    set x to library math.combinations using 2000000000, 1000000000
otherwise
    show "combinations too large"
end try
set thirds to list of 0.3333333333, 1
set spread to library stats.variance using thirds
show spread
set big to list of 9000000000000000000, 9000000000000000000
set middle to library stats.mean using big
show middle
try
    set x to library text.split using "a", ""
otherwise
    show "empty separator"
end try
set total to library stats.sum using empty_scores
show total"#;
    let result = run(source);
    assert!(result.ok, "{}", result.message);
    assert_eq!(
        result.output,
        b"empty\nnegative\ntoo large\nfactorial too large\n2\ncombinations too large\n0.1111111111\n9000000000000000000\nempty separator\n0\n"
    );
}

#[test]
#[cfg(feature = "candidate-library-extended")]
fn size_and_work_limits_stop_the_run_even_inside_try() {
    let oversized = r#"try
    set x to library text.repeat using "abcd", 1000000000
otherwise
    show "caught"
end try
show "finished""#;
    let result = run(oversized);
    assert!(!result.ok, "{}", result.message);
    assert!(result.output.is_empty());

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

#[test]
#[cfg(feature = "candidate-library-extended")]
fn approved_catalog_entries_are_unchanged() {
    let result = run(
        "show library text.length using \"café\"\nshow library text.find using \"café\", \"é\"",
    );
    assert!(result.ok, "{}", result.message);
    assert_eq!(result.output, b"4\n4\n");
}
