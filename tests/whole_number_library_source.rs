#![forbid(unsafe_code)]

const SOURCE: &str = include_str!("../examples/candidates/whole-number-planning.vilok");

fn play(source: &str) -> vilok::web::play::PlayResult {
    vilok::web::play::run(source, "", 4096)
}

#[test]
fn candidate_example_agrees_in_cli_and_playground() {
    let native = std::process::Command::new(env!("CARGO_BIN_EXE_vilok"))
        .args(["run", "examples/candidates/whole-number-planning.vilok"])
        .output()
        .unwrap();
    let web = play(SOURCE);
    if cfg!(feature = "candidate-whole-number-library") {
        assert!(
            native.status.success(),
            "{}",
            String::from_utf8_lossy(&native.stderr)
        );
        assert!(web.ok, "{}", web.message);
        assert_eq!(native.stdout, b"42\n252\nyes\n-1\nyes\nyes\n");
        assert_eq!(web.output, native.stdout);
    } else {
        assert!(!native.status.success());
        assert!(!web.ok);
        assert!(web.output.is_empty());
    }
}

#[cfg(feature = "candidate-whole-number-library")]
#[test]
fn handles_zero_negative_scaled_and_signed_range_values() {
    let result = play(
        r#"set a to library math.gcd using -12, 18
set b to library math.gcd using 0, 0
set c to library math.lcm using 0, -9223372036854775808
set d to library math.sign using 0
set e to library math.is_divisible using -9223372036854775808, -1
set f to library math.is_even using -9223372036854775808
set g to library math.is_odd using 9223372036854775807
set h to library math.gcd using 12.00, 8
show a
show b
show c
show d
show e
show f
show g
show h"#,
    );
    assert!(result.ok, "{}", result.message);
    assert_eq!(result.output, b"6\n0\n0\n0\nyes\nyes\nyes\n4\n");
}

#[cfg(feature = "candidate-whole-number-library")]
#[test]
fn checker_rejects_wrong_arity_and_kind_before_execution() {
    for call in [
        "math.sign using \"x\"",
        "math.gcd using 1",
        "math.is_even using 1, 2",
    ] {
        let source = format!("show \"before\"\nset x to library {call}");
        let result = play(&source);
        assert!(!result.ok, "{source}");
        assert!(result.output.is_empty());
    }
}

#[cfg(feature = "candidate-whole-number-library")]
#[test]
fn recoverable_and_fatal_errors_have_distinct_boundaries() {
    for call in [
        "math.gcd using 1.5, 2",
        "math.lcm using 0, 2.5",
        "math.sign using -0.5",
        "math.is_even using 0.1",
        "math.is_divisible using 1, 0",
    ] {
        let source =
            format!("try\n  set x to library {call}\notherwise\n  show \"bad data\"\nend try");
        let result = play(&source);
        assert!(result.ok, "{source}: {}", result.message);
        assert_eq!(result.output, b"bad data\n");
    }
    for call in [
        "math.gcd using -9223372036854775808, 0",
        "math.lcm using 9223372036854775807, 2",
    ] {
        let source = format!(
            "try\n  set x to library {call}\notherwise\n  show \"should not recover\"\nend try"
        );
        let result = play(&source);
        assert!(!result.ok, "{source}");
        assert!(result.output.is_empty());
        assert!(
            result.message.contains("Number range"),
            "{}",
            result.message
        );
    }
}
