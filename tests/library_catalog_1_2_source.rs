#![forbid(unsafe_code)]
//! Catalog 1.2.0: thirteen library calls with new meaning, on in every build
//! with the pure library enabled. Source-level checks through the real
//! parser, checker and interpreter, natively and through the playground path.
use std::process::Command;

const SOURCE: &str = include_str!("../docs/design/library-catalog-1-2.vilok");
const EXPECTED: &[u8] = b"INV-0042.csv    |\nINV-0042.csv\n0042\n13\nyes\nno\n2\n2.1381\n82.5\n10, 30, 60, 100\n30, 50, 70\n20, 30\n25\nno change from zero\n";

fn run(source: &str) -> vilok::web::play::PlayResult {
    vilok::web::play::run(source, "", 4096)
}

#[test]
fn example_matches_natively_and_in_the_playground() {
    let native = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .args(["run", "docs/design/library-catalog-1-2.vilok"])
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
        assert!(!native.status.success());
        assert!(native.stdout.is_empty());
        assert!(!web.ok);
        assert!(web.output.is_empty());
    }
}

#[test]
#[cfg(feature = "candidate-library")]
fn wrong_kinds_and_arity_fail_before_any_step_runs() {
    for source in [
        "show \"before\"\nset x to library text.trim_start using 5",
        "show \"before\"\nset x to library text.remove_prefix using \"a\"",
        "show \"before\"\nset x to library text.find_last using \"a\", 1",
        "show \"before\"\nset x to library text.is_number using 12",
        "show \"before\"\nset x to library math.percent_change using \"1\", 2",
        "show \"before\"\nset n to list of 1, 2\nset x to library stats.standard_deviation using n",
        "show \"before\"\nset n to list of 1, 2\nset x to library stats.weighted_mean using n, 2",
        "show \"before\"\nset w to list of \"a\"\nset x to library stats.cumulative_sums using w",
        "show \"before\"\nset n to list of 1, 2\nset x to library stats.sliding_sums using n",
        "show \"before\"\nset n to list of 1, 2\nset x to library stats.moving_averages using n, \"2\"",
    ] {
        let result = run(source);
        assert!(!result.ok, "{source}");
        assert!(result.output.is_empty(), "{source}");
    }
}

#[test]
#[cfg(feature = "candidate-library")]
fn results_feed_ordinary_list_and_condition_syntax() {
    let source = r#"set sales to list of 1.5, 2.5, 4
set running to library stats.cumulative_sums using sales
show last item of running
show length of running
for each total in running
    show total
end for
set ok to library text.is_number using "7"
if ok is yes
    show "number"
end if"#;
    let result = run(source);
    assert!(result.ok, "{}", result.message);
    assert_eq!(result.output, b"8\n3\n1.5\n4\n8\nnumber\n");
}

#[test]
#[cfg(feature = "candidate-library")]
fn data_errors_are_catchable() {
    let source = r#"set one to list of 5
try
    set x to library stats.sample_standard_deviation using one, 2
otherwise
    show "needs two"
end try
try
    set x to library stats.standard_deviation using one, 11
otherwise
    show "too many places"
end try
set weights to list of 0
try
    set x to library stats.weighted_mean using one, weights
otherwise
    show "zero weights"
end try
set two to list of 1, 2
try
    set x to library stats.weighted_mean using one, two
otherwise
    show "length mismatch"
end try
try
    set x to library stats.sliding_sums using one, 2
otherwise
    show "window too long"
end try
try
    set x to library stats.moving_averages using two, 0
otherwise
    show "window zero"
end try
remove item 1 from one
try
    set x to library stats.cumulative_sums using one
otherwise
    show "empty"
end try
try
    set x to library text.find_last using "abc", ""
otherwise
    show "empty search"
end try
show library stats.standard_deviation using two, 3"#;
    let result = run(source);
    assert!(result.ok, "{}", result.message);
    assert_eq!(
        result.output,
        b"needs two\ntoo many places\nzero weights\nlength mismatch\nwindow too long\nwindow zero\nempty\nempty search\n0.5\n"
    );
}

#[test]
#[cfg(feature = "candidate-library")]
fn exact_intermediates_regressions() {
    let source = r#"set tiny to list of 0, 0.000002
show library stats.standard_deviation using tiny, 10
set wide_gap to list of 0, 8000000000
show library stats.standard_deviation using wide_gap, 0
show library stats.sample_standard_deviation using wide_gap, 2
show library math.percent_change using 100000000000000000, 200000000000000000
show library math.percent_change using -50, -25
set values to list of 2, 4
set heavy to list of 4000000000000000000, 4000000000000000000
show library stats.weighted_mean using values, heavy
set big to list of 5000000000000000000, 5000000000000000000, 4000000000000000000
show library stats.moving_averages using big, 2
try
    set too_big to library stats.sliding_sums using big, 2
otherwise
    show "sum too large"
end try
set mixed to list of 5, -8, 3, -1.5
show library stats.cumulative_sums using mixed
show library stats.sliding_sums using mixed, 2
show library stats.moving_averages using mixed, 3"#;
    let result = run(source);
    assert!(result.ok, "{}", result.message);
    assert_eq!(
        String::from_utf8(result.output).unwrap(),
        "0.000001\n4000000000\n5656854249.49\n100\n-50\n3\n5000000000000000000, 4500000000000000000\nsum too large\n5, -3, 0, -1.5\n-3, -5, 1.5\n0, -2.1666666667\n"
    );
}

#[test]
#[cfg(feature = "candidate-library")]
fn negative_weights_are_refused() {
    let result = run(
        "set v to list of 1, 2\nset w to list of 1, -1\ntry\n    set x to library stats.weighted_mean using v, w\notherwise\n    show \"negative\"\nend try",
    );
    assert!(result.ok, "{}", result.message);
    assert_eq!(result.output, b"negative\n");
}

#[test]
#[cfg(feature = "candidate-library")]
fn work_limits_stop_the_run_even_inside_try() {
    let exhausted = r#"set values to list of 1, 2, 3, 4, 5, 6, 7, 8
try
    repeat 1000000 times
        set x to library stats.moving_averages using values, 3
    end repeat
otherwise
    show "caught"
end try
show "finished""#;
    let result = run(exhausted);
    assert!(!result.ok, "{}", result.message);
    assert!(result.output.is_empty());
}
