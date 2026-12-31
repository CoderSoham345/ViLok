#![forbid(unsafe_code)]
//! Tasks may be written in any order. Every case here is checked in every
//! order of its tasks, and each order must give the same answer.

use std::process::Command;
use vilok::budget::Budgets;
use vilok::engine::{check, check_project_with_budgets};

fn orders<'a>(tasks: &[&'a str]) -> Vec<Vec<&'a str>> {
    if tasks.is_empty() {
        return vec![Vec::new()];
    }
    let mut all = Vec::new();
    for first in 0..tasks.len() {
        let mut others = tasks.to_vec();
        let task = others.remove(first);
        for mut order in orders(&others) {
            order.insert(0, task);
            all.push(order);
        }
    }
    all
}

fn source(main: &str, order: &[&str]) -> String {
    format!("{main}\n{}", order.join("\n"))
}

fn run(source: &str) -> Result<String, String> {
    let mut output = Vec::new();
    check(source)?.run(&mut &b""[..], &mut output)?;
    Ok(String::from_utf8(output).unwrap())
}

fn prints(main: &str, tasks: &[&str], expected: &str) {
    for order in orders(tasks) {
        let source = source(main, &order);
        assert_eq!(run(&source).as_deref(), Ok(expected), "{source}");
    }
}

/// Every order is refused at check time, pointing at the step `at`.
fn refuses(main: &str, tasks: &[&str], at: &str, expected: &str) {
    for order in orders(tasks) {
        let source = source(main, &order);
        let line = source.lines().position(|line| line == at).unwrap() + 1;
        let error = check(&source).err().unwrap_or_else(|| panic!("{source}"));
        assert_eq!(
            error,
            format!("Line {line}: {expected} No steps ran."),
            "{source}"
        );
    }
}

const TIDY: &str = "task tidy using word as text\ngive back uppercase of word\nend task";
const LONG: &str = "task long using word as text\nif length of word is more than 2\ngive back yes\nend if\ngive back no\nend task";
const WORDS: &str = "set words to list of \"tea\", \"jam\", \"no\"";

#[test]
fn a_mapping_task_may_come_later() {
    let caller = "task tidy_all using words as list of text\nset tidied to map words using tidy\ngive back tidied\nend task";
    let main = format!("{WORDS}\nset result to tidy_all using words\nshow result");
    prints(&main, &[caller, TIDY], "TEA, JAM, NO\n");
}

#[test]
fn a_filtering_task_may_come_later() {
    let caller = "task keep_long using words as list of text\nset kept to filter words using long\ngive back kept\nend task";
    let main = format!("{WORDS}\nset result to keep_long using words\nshow result");
    prints(&main, &[caller, LONG], "tea, jam\n");
}

#[test]
fn yes_no_lists_may_be_mapped_by_a_later_task() {
    let caller = "task flip_all using amount as number\nset answers to list of yes, no\nset flipped to map answers using flip\nshow flipped\ngive back amount\nend task";
    let flip = "task flip using answer as boolean\ngive back answer is no\nend task";
    prints(
        "set result to flip_all using 1",
        &[caller, flip],
        "no, yes\n",
    );
}

#[test]
fn list_steps_inside_nested_blocks_may_use_later_tasks() {
    let caller = "task report using words as list of text
repeat 1 times
if 1 is 1
try
set kept to filter words using long
set tidied to map kept using tidy
give back tidied
otherwise
show \"not reached\"
end try
end if
end repeat
give back words
end task";
    let main = format!("{WORDS}\nset result to report using words\nshow result");
    prints(&main, &[caller, TIDY, LONG], "TEA, JAM\n");
}

#[test]
fn calls_procedures_and_lists_mix_in_every_order() {
    let tasks = [
        "task label using word as text\nset plain to tidy using word\nset strong as text to add_mark using plain\ngive back strong\nend task",
        "task add_mark using word as text\ngive back word with \"!\"\nend task",
        TIDY,
        "task show_labels using words as list of text\nset labels to map words using label\nshow labels\nend task",
        "task start using words as list of text\ndo show_labels using words\ngive back \"done\"\nend task",
    ];
    let main = format!("{WORDS}\nset result to start using words\nshow result");
    prints(&main, &tasks, "TEA !, JAM !, NO !\ndone\n");
}

#[test]
fn a_task_file_may_hold_the_later_task() {
    let caller = "task tidy_all using words as list of text\nset tidied to map words using tidy\ngive back tidied\nend task\n";
    let main = format!("{WORDS}\nset result to tidy_all using words\nshow result\n");
    for files in [[caller, TIDY], [TIDY, caller]] {
        let program = check_project_with_budgets(&main, &files, &Budgets::default()).unwrap();
        let mut output = Vec::new();
        program.run(&mut &b""[..], &mut output).unwrap();
        assert_eq!(output, b"TEA, JAM, NO\n");
    }
}

#[test]
fn a_wrong_result_kind_is_refused_in_every_order() {
    // Before, writing 'size' after its caller let this through the checker.
    refuses(
        "set result to sizes using 1",
        &[
            "task sizes using amount as number\nset numbers to list of 1, 2\nset named to map numbers using size\ngive back amount\nend task",
            "task size using amount as number\ngive back \"big\"\nend task",
        ],
        "set named to map numbers using size",
        "Task 'size' must return numbers, the kind held by this list.",
    );
    refuses(
        "set result to shout using \"hi\"",
        &[
            "task shout using word as text\nset words to list of word\nset kept to filter words using tidy\ngive back word\nend task",
            TIDY,
        ],
        "set kept to filter words using tidy",
        "Task 'tidy' must return yes or no to filter this list.",
    );
}

#[test]
fn a_wrong_input_or_a_task_without_a_result_is_refused_in_every_order() {
    let caller = "task count_all using amount as number\nset numbers to list of 1, 2\nset changed to map numbers using tidy\ngive back amount\nend task";
    refuses(
        "set result to count_all using 1",
        &[caller, TIDY],
        "set changed to map numbers using tidy",
        "Task 'tidy' expects text, but this list holds numbers.",
    );
    refuses(
        "set result to count_all using 1",
        &[
            caller,
            "task tidy using amount as number\nshow amount\nend task",
        ],
        "set changed to map numbers using tidy",
        "Task 'tidy' does not return a value, so it cannot map this list.",
    );
}

#[test]
fn the_first_wrong_list_step_in_the_file_is_named() {
    // Calls make the checker read 'inner', then 'outer', then 'name_it'.
    let source = "set result to outer using 1
task outer using amount as number
set numbers to list of 1
set first_try to map numbers using name_it
set part to inner using amount
give back part
end task
task inner using amount as number
set numbers to list of 1
set second_try to filter numbers using name_it
give back amount
end task
task name_it using amount as number
set part to outer using amount
give back \"one\"
end task";
    let error = check(source).err().unwrap();
    assert!(error.starts_with("Line 4: Task 'name_it' must return numbers"));
}

#[test]
fn a_task_that_calls_itself_is_still_refused_in_every_order() {
    let tasks = [
        "task ping using amount as number\nset next to pong using amount\ngive back next\nend task",
        "task pong using amount as number\nset next to ping using amount\ngive back next\nend task",
    ];
    for order in orders(&tasks) {
        let error = check(&source("set result to ping using 1", &order))
            .err()
            .unwrap();
        assert!(
            error.starts_with("Line 1: Recursive task calls are not supported: 'p"),
            "{error}"
        );
    }
}

#[test]
fn a_list_step_cycle_that_finishes_keeps_working_in_every_order() {
    // The checker has always allowed these; the call-depth limit guards them.
    prints(
        "set result to halve using 8\nshow result",
        &[
            "task halve using amount as number\nif amount is less than 2\ngive back amount\nend if\nset half to amount / 2\nset halves to list of half\nset smaller to map halves using pass_on\nset total to sum of smaller\ngive back total\nend task",
            "task pass_on using amount as number\nset numbers to list of amount\nset passed to map numbers using halve\nset total to sum of passed\ngive back total\nend task",
        ],
        "1\n",
    );
}

#[test]
fn a_filter_and_map_cycle_has_one_answer_in_every_order() {
    prints(
        "set result to grow using 1\nshow result",
        &[
            "task grow using amount as number\nif amount is more than 2\ngive back amount\nend if\nset numbers to list of amount\nset kept to filter numbers using fits\nset total to sum of kept\ngive back total\nend task",
            "task fits using amount as number\nset bigger to amount + 2\nset numbers to list of bigger\nset grown to map numbers using grow\nset total to sum of grown\nif total is 3\ngive back yes\nend if\ngive back no\nend task",
        ],
        "1\n",
    );
}

#[test]
fn a_task_may_map_text_with_itself() {
    prints(
        "set result to shrink using \"tea\"\nshow result",
        &[
            "task shrink using word as text\nif length of word is 0\ngive back \"end\"\nend if\nset words to list of \"\"\nset ended to map words using shrink\nset last to first item of ended\ngive back word with last\nend task",
        ],
        "tea end\n",
    );
}

#[test]
fn an_endless_list_step_cycle_stops_at_the_call_depth_limit() {
    let tasks = [
        "task tick using word as text\nset words to list of word\nset next to map words using tock\ngive back word\nend task",
        "task tock using word as text\nset words to list of word\nset next to map words using tick\ngive back word\nend task",
    ];
    for order in orders(&tasks) {
        let error = run(&source("set result to tick using \"a\"", &order)).unwrap_err();
        assert!(
            error.contains("This run reached its task call-depth limit."),
            "{error}"
        );
    }
}

#[test]
fn a_cycle_does_not_hide_a_wrong_result_kind() {
    refuses(
        "set result to name_it using 1",
        &[
            "task name_it using amount as number\nif amount is more than 9\nset numbers to list of 1\nset named to map numbers using name_it\nend if\ngive back \"small\"\nend task",
        ],
        "set named to map numbers using name_it",
        "Task 'name_it' must return numbers, the kind held by this list.",
    );
}

#[test]
fn the_example_runs_in_the_terminal_and_the_playground() {
    let path = "examples/task-order.vilok";
    let ran = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .args(["run", path])
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let expected = "Guests: MIRA, SAM, LI\nLong names: MIRA\n";
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), expected);
    let played = vilok::web::play::run(include_str!("../examples/task-order.vilok"), "", 4096);
    assert!(played.ok, "{}", played.message);
    assert_eq!(String::from_utf8(played.output).unwrap(), expected);
}
