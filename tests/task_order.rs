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

/// Every order is refused with a message that names one real cycle.
fn recursive(main: &str, tasks: &[&str], names: &[&str]) {
    let loops: Vec<String> = (0..names.len())
        .map(|first| {
            let mut path = names.to_vec();
            path.rotate_left(first);
            path.push(path[0]);
            let path: Vec<_> = path.iter().map(|name| format!("'{name}'")).collect();
            format!(
                "Line 1: Recursive task calls are not supported: {}. No steps ran.",
                path.join(" -> ")
            )
        })
        .collect();
    for order in orders(tasks) {
        let source = source(main, &order);
        let error = check(&source).err().unwrap_or_else(|| panic!("{source}"));
        assert!(loops.contains(&error), "{error}\n{source}");
    }
}

/// One step for each way a task can use another number task or procedure.
fn step(kind: &str, name: &str) -> String {
    match kind {
        "call" => format!("set part to {name} using amount"),
        "typed call" => format!("set part as number to {name} using amount"),
        "do" => format!("do {name} using amount"),
        "map" => format!("set numbers to list of amount\nset part to map numbers using {name}"),
        "filter" => {
            format!("set numbers to list of amount\nset part to filter numbers using {name}")
        }
        _ => unreachable!(),
    }
}

/// A task that `user` can reach through `kind`, holding the given steps.
fn task(name: &str, used_by: &str, steps: &str) -> String {
    let result = match used_by {
        "do" => "",
        "filter" => "give back yes\n",
        _ => "give back amount\n",
    };
    format!("task {name} using amount as number\n{steps}\n{result}end task")
}

const KINDS: [&str; 5] = ["call", "typed call", "do", "map", "filter"];

#[test]
fn a_task_cannot_use_itself_in_any_way() {
    for kind in KINDS {
        let own = task("again", kind, &step(kind, "again"));
        recursive("show 1", &[&own], &["again"]);
    }
}

#[test]
fn every_mix_of_two_steps_in_a_cycle_is_refused_in_every_order() {
    for there in KINDS {
        for back in KINDS {
            let first = task("first", back, &step(there, "second"));
            let second = task("second", there, &step(back, "first"));
            recursive("show 1", &[&first, &second], &["first", "second"]);
            // The same two tasks are fine once the way back is gone.
            let second = task("second", there, "show amount");
            for order in orders(&[&first, &second]) {
                let source = source("show 1", &order);
                assert!(check(&source).is_ok(), "{there} {back}\n{source}");
            }
        }
    }
}

#[test]
fn a_cycle_of_tasks_without_inputs_is_refused_in_every_order() {
    for (step, result) in [
        ("do second", ""),
        ("set part to second", "give back 1\n"),
        ("set part as number to second", "give back 1\n"),
    ] {
        let first = format!("task first\n{step}\ngive back 1\nend task");
        let second = format!("task second\nset part to first\n{result}end task");
        recursive("show 1", &[&first, &second], &["first", "second"]);
    }
}

#[test]
fn a_longer_cycle_through_every_kind_of_step_is_refused() {
    let tasks = [
        task("one", "filter", &step("do", "two")),
        task("two", "do", &step("map", "three")),
        task("three", "map", &step("call", "four")),
        task("four", "call", &step("filter", "one")),
    ];
    let tasks: Vec<_> = tasks.iter().map(String::as_str).collect();
    recursive("show 1", &tasks, &["one", "two", "three", "four"]);
}

#[test]
fn cycles_inside_nested_blocks_are_refused() {
    for (open, close) in [
        ("if amount is 1", "end if"),
        ("if amount is 1\nshow 1\notherwise", "end if"),
        ("repeat 2 times", "end repeat"),
        ("try", "otherwise\nshow 1\nend try"),
        ("try\nshow 1\notherwise", "end try"),
        (
            "if amount is 1\ntry\nrepeat 2 times",
            "end repeat\notherwise\nshow 1\nend try\nend if",
        ),
    ] {
        for kind in KINDS {
            let steps = format!("{open}\n{}\n{close}", step(kind, "second"));
            let first = task("first", "map", &steps);
            let second = task("second", kind, &step("map", "first"));
            recursive("show 1", &[&first, &second], &["first", "second"]);
        }
    }
}

#[test]
fn cycles_across_task_files_are_refused() {
    for kind in KINDS {
        let first = task("first", "map", &step(kind, "second"));
        let second = task("second", kind, &step("map", "first"));
        let entry = format!("show 1\n{first}\n");
        for (main, files) in [
            (entry.as_str(), vec![second.as_str()]),
            ("show 1\n", vec![first.as_str(), second.as_str()]),
            ("show 1\n", vec![second.as_str(), first.as_str()]),
        ] {
            let error = check_project_with_budgets(main, &files, &Budgets::default())
                .err()
                .unwrap();
            assert!(
                error.contains("Recursive task calls are not supported: '"),
                "{error}"
            );
        }
    }
}

#[test]
fn a_cycle_is_refused_even_when_it_would_finish() {
    // These ran to the end before cycles through list steps were refused.
    recursive(
        "set result to halve using 8\nshow result",
        &[
            "task halve using amount as number\nif amount is less than 2\ngive back amount\nend if\nset half to amount / 2\nset halves to list of half\nset smaller to map halves using pass_on\nset total to sum of smaller\ngive back total\nend task",
            "task pass_on using amount as number\nset numbers to list of amount\nset passed to map numbers using halve\nset total to sum of passed\ngive back total\nend task",
        ],
        &["halve", "pass_on"],
    );
    recursive(
        "do nothing_to_do using 1",
        &[
            "task nothing_to_do using amount as number\nset numbers to an empty list of numbers\nset same to map numbers using keep_it\nend task",
            "task keep_it using amount as number\ndo nothing_to_do using amount\ngive back amount\nend task",
        ],
        &["nothing_to_do", "keep_it"],
    );
}

#[test]
fn a_task_name_that_is_not_a_step_is_not_a_cycle() {
    // Quoted text, notes and record fields may all repeat a task's name.
    prints(
        "set result to tidy using \"tea\"\nshow result",
        &[
            "task tidy using word as text\nnote do tidy using word\nset said to \"tidy\"\nset item to record\ntidy: \"box\"\nend record\nset tidy of item to \"bag\"\nshow said\nshow \"do tidy using word\"\ngive back uppercase of word\nend task",
        ],
        "tidy\ndo tidy using word\nTEA\n",
    );
    // A task may share a word with a built-in step. That step is not a call.
    prints(
        "set result to copy using 2\nshow result",
        &[
            "task copy using amount as number\nset numbers to list of amount\nset others to copy of numbers\nset total to sum of others\ngive back total\nend task",
        ],
        "2\n",
    );
    prints(
        "set result to record using 2\nshow result",
        &[
            "task record using amount as number\nset item to record\nprice: amount\nend record\nset cost to price of item\ngive back cost\nend task",
        ],
        "2\n",
    );
    prints(
        "set numbers to list of 1, 2\nset result to map using 2\nshow result",
        &[
            "task map using amount as number\nset numbers to list of amount\nset others to map numbers using twice\nset total to sum of others\ngive back total\nend task",
            "task twice using amount as number\ngive back amount * 2\nend task",
        ],
        "4\n",
    );
}

#[cfg(feature = "candidate-tables")]
#[test]
fn a_task_named_table_can_make_a_table() {
    prints(
        "set result to table using 2\nshow result",
        &[
            "task table using amount as number\nset sales to table\ncolumn price as number\nend table\nadd row amount to sales\nset total to rows of sales\ngive back total\nend task",
        ],
        "1\n",
    );
}

#[test]
fn a_value_that_shares_a_task_name_keeps_its_own_message() {
    let error = check(
        "show 1\ntask tidy using amount as number\nset tidy to list of amount\ngive back amount\nend task",
    )
    .err()
    .unwrap();
    assert!(!error.contains("Recursive"), "{error}");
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
