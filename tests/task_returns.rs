#![forbid(unsafe_code)]

use std::process::Command;
use vilok::engine::check;

fn run(source: &str) -> Result<String, String> {
    let mut output = Vec::new();
    check(source)?.run(&mut &b""[..], &mut output)?;
    Ok(String::from_utf8(output).unwrap())
}

fn check_error(source: &str) -> String {
    check(source).err().expect("invalid task accepted")
}

#[test]
fn branch_local_returns_run_in_cli_and_shared_playground() {
    let path = "examples/checked-task-returns.vilok";
    let source = include_str!("../examples/checked-task-returns.vilok");
    let invoke = |action| {
        Command::new(env!("CARGO_BIN_EXE_vilok"))
            .args([action, path])
            .output()
            .unwrap()
    };
    let checked = invoke("check");
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    let ran = invoke("run");
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(
        ran.stdout,
        b"Small order: 12\nBulk order: 20\nUnit cost: 5\nZero quantity: 0\n"
    );
    let played = vilok::web::play::run(source, "", 4096);
    assert!(played.ok, "{}", played.message);
    assert_eq!(played.output, ran.stdout);
}

#[test]
fn nested_branches_early_return_and_mapper_filter_paths() {
    let source = r#"set prices to list of 2, 5, 3
set totals to map prices using quote
show totals
set large to filter totals using qualifying
show large
task quote using quantity as number
    if quantity is less than 4
        if quantity is 2
            give back 12
        otherwise
            set retail to quantity * 6
            give back retail
        end if
    otherwise
        set bulk to quantity * 4
        give back bulk
    end if
end task
task qualifying using total as number
    if total is at least 18
        give back yes
    end if
    give back no
end task"#;
    assert_eq!(run(source).unwrap(), "12, 20, 18\n20, 18\n");
}

#[test]
fn loops_can_return_early_and_final_return_handles_empty_path() {
    let source = r#"set first to first_match using 3
show first
set none to first_match using 0
show none
set one to once using 4
show one
task first_match using limit as number
    repeat each place from 1 to limit
        if place is at least 2
            give back place
        end if
    end repeat
    give back 0
end task
task once using value as number
    repeat until value is 4
        set answer to value * 2
        give back answer
    end repeat
end task"#;
    assert_eq!(run(source).unwrap(), "2\n0\n8\n");
}

#[test]
fn return_kinds_agree_even_when_a_branch_is_not_run() {
    let source = r#"show "before"
set result to choose using 2
task choose using number_input as number
    if number_input is 1
        give back "wrong kind"
    end if
    give back number_input
end task"#;
    let error = check_error(source);
    assert!(
        error.contains("Every task return must have the same kind"),
        "{error}"
    );
    assert!(error.contains("Line 5:"), "{error}");
    assert!(error.contains("No steps ran."), "{error}");
}

#[test]
fn a_return_in_a_maybe_skipped_block_is_not_a_fallback() {
    for body in [
        "if value is 1\ngive back 9\nend if",
        "repeat value times\ngive back 9\nend repeat",
        "try\ngive back 1 / value\notherwise\nshow \"no value\"\nend try",
        "repeat until value is 0\nif value is 1\nbreak\nend if\ngive back 9\nend repeat",
        "repeat until value is 0\nif value is 1\ncontinue\nend if\ngive back 9\nend repeat",
    ] {
        let source = format!(
            "set result to chosen using 2\ntask chosen using value as number\n{body}\nend task"
        );
        let error = check_error(&source);
        assert!(
            error.contains("Every path through a returning task"),
            "{error}"
        );
        assert!(error.contains("No steps ran."), "{error}");
    }
}

#[cfg(feature = "candidate-tuples")]
#[test]
fn branch_local_tuple_results_keep_the_same_shape() {
    let source = r#"set answer to quote using 2
show position 1 of answer
show position 2 of answer
task quote using amount as number
    if amount is less than 4
        set first to amount * 6
        give back tuple of first, "BDT"
    otherwise
        set second to amount * 4
        give back tuple of second, "BDT"
    end if
end task"#;
    assert_eq!(run(source).unwrap(), "12\nBDT\n");
    let error =
        check_error(&source.replace("tuple of second, \"BDT\"", "tuple of \"BDT\", second"));
    assert!(error.contains("same ordered scalar kinds and arity"));
}
