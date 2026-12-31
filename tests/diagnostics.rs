use std::{
    fs::{self, OpenOptions},
    io::{Seek, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

struct ScriptFile(PathBuf);

impl ScriptFile {
    fn new(source: &[u8]) -> Self {
        for _ in 0..100 {
            let serial = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("ViLok test {} {serial}.vilok", std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    let script = Self(path);
                    file.write_all(source).unwrap();
                    return script;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("could not create test script: {error}"),
            }
        }
        panic!("could not choose a unique test script name");
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScriptFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn invoke(command: &str, path: &Path, input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .arg(command)
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn check_error(source: &[u8], line: usize, message: &str) {
    let script = ScriptFile::new(source);
    let output = invoke("check", script.path(), b"");
    assert!(!output.status.success(), "unexpected success");
    assert!(
        output.stdout.is_empty(),
        "unexpected output: {:?}",
        output.stdout
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(&format!("Line {line}:")), "{stderr}");
    assert!(stderr.contains(message), "{stderr}");
    assert!(stderr.contains("No steps ran."), "{stderr}");
}

#[test]
fn actionable_errors_distinguish_missing_words_and_values() {
    for (source, message) in [
        (
            "set total to\n",
            "Add a value after 'to', like 'set price to 20'.",
        ),
        (
            "ask for text\n",
            "Add 'as' and a name, like 'ask for text as name'.",
        ),
        (
            "ask for text as\n",
            "Add a name after 'as', like 'ask for text as name'.",
        ),
        (
            "ask for a number\n",
            "Add 'as' and a name, like 'ask for a number as age'.",
        ),
        (
            "ask for a number as\n",
            "Add a name after 'as', like 'ask for a number as age'.",
        ),
        (
            "if age\n",
            "Set 'age' to yes or no first, or compare it like 'if age is 18'.",
        ),
        (
            "if age is\n",
            "Add a value after 'is', like 'if age is 18'.",
        ),
        (
            "repeat\n",
            "Add a whole-number count and 'times', like 'repeat 3 times'.",
        ),
        (
            "repeat 3\n",
            "Add 'times' after the count, like 'repeat 3 times'.",
        ),
        (
            "repeat times\n",
            "Add a whole-number count before 'times', like 'repeat 3 times'.",
        ),
    ] {
        check_error(source.as_bytes(), 1, message);
    }
}

#[test]
fn typo_and_capitalized_commands_get_only_unambiguous_spelling_help() {
    check_error(
        b"shwo \"Hello\"\n",
        1,
        "Did you mean 'show'? Commands are lowercase.",
    );
    check_error(
        b"Show \"Hello\"\n",
        1,
        "Commands are lowercase. Write 'show'.",
    );
    check_error(b"print \"Hello\"\n", 1, "Use 'show' to display something");
}

#[test]
fn unknown_task_names_get_one_edit_suggestions() {
    check_error(
        b"set result to doubl using 3\n\
task double using value as number\n\
give back value * 2\n\
end task\n",
        1,
        "Unknown task 'doubl'. Did you mean 'double'?",
    );
}

#[test]
fn missing_quotes_and_markdown_fences_get_specific_help() {
    check_error(
        b"show Hello there\n",
        1,
        "Put multi-word text in double quotes, like 'show \"Hello there\"'.",
    );
    check_error(
        b"set message to Hello there\n",
        1,
        "Put text in double quotes, like 'set message to \"Hello there\"'.",
    );
    check_error(
        b"show \"Hello\" extra\n",
        1,
        "The closing quote ends the text. Remove extra words or put them inside the quotes",
    );
    check_error(
        b"```vilok\nshow \"Hello\"\n```\n",
        1,
        "Copy only the ViLok code between the Markdown fences; do not include the fences.",
    );
}

#[test]
fn otherwise_errors_point_to_the_unexpected_word_and_show_a_valid_context() {
    check_error(
        b"otherwise\n",
        1,
        "Check the matching 'if', 'repeat', 'for each' or 'try' above this line. Use 'otherwise' inside an 'if', like 'if age is 18', or inside a 'try'.",
    );
    check_error(
        b"if 1 is 1\nshow \"yes\"\notherwise\nshow \"no\"\notherwise\nend if\n",
        5,
        "Use 'otherwise' only once in an 'if'; close the block with 'end if'.",
    );
}

#[test]
fn diagnostics_json_reports_one_line_and_source_excerpt() {
    let script = ScriptFile::new(b"show \"ok\"\nset total is 1\n");
    let output = invoke("diagnostics", script.path(), b"");
    assert!(
        output.status.success(),
        "diagnostics command should return JSON"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("\"passed\":false"));
    assert!(stdout.contains("\"line\":2"));
    assert!(stdout.contains("set total is 1"));
    assert!(stdout.contains("Try 'set price to 20'"));
}

#[test]
fn useful_existing_errors_and_curly_quote_behavior_remain() {
    check_error(
        b"show \"unfinished\n",
        1,
        "Close the text with a double quote (\").",
    );
    check_error(
        "show “Hello”\n".as_bytes(),
        1,
        "Use straight double quotes, like \"Hello\".",
    );
    check_error(b"show 1+2\n", 1, "Leave spaces around '+'.");
    check_error(
        b"set total is 1\n",
        1,
        "Try 'set price to 20'. Use 'is' only for comparisons.",
    );

    let script = ScriptFile::new("show \"Hello, 世界 😊 “yes”\"\nshow \"\"\n".as_bytes());
    let output = invoke("run", script.path(), b"");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Hello, 世界 😊 “yes”"));
    assert!(stdout.ends_with("\n\n"));
}

#[test]
fn diagnostics_do_not_echo_long_names_or_terminal_controls() {
    let long_name = "a".repeat(10_000);
    let source = format!("show {long_name}\n");
    let script = ScriptFile::new(source.as_bytes());
    let output = invoke("check", script.path(), b"");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.len() < 256);
    assert!(!stderr.contains(&long_name));

    let source = format!("set {long_name} to 1\nset {long_name} to \"text\"\n");
    let script = ScriptFile::new(source.as_bytes());
    let output = invoke("check", script.path(), b"");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.len() < 256);
    assert!(!stderr.contains(&long_name));

    let script = ScriptFile::new(b"show \"hello\x1b[31m\"\n");
    let output = invoke("check", script.path(), b"");
    assert!(!output.status.success());
    assert!(!output.stderr.contains(&0x1b));

    let script = ScriptFile::new(b"ask for text as name\nshow name\n");
    let output = invoke("run", script.path(), b"\x1b[31m\nAda\n");
    assert!(output.status.success());
    assert!(!output.stdout.contains(&0x1b));
    assert!(String::from_utf8_lossy(&output.stdout).contains("control characters"));
}

#[test]
fn failed_checks_never_print_or_prompt_even_after_earlier_steps() {
    let source = b"show \"before\"\nask for text as name\notherwise\n";
    for command in ["check", "run"] {
        let script = ScriptFile::new(source);
        let output = invoke(command, script.path(), b"");
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("Line 3:"));
        assert!(stderr.contains("No steps ran."));
        assert!(!stderr.contains("name:"));
        assert!(!stderr.contains("before"));
    }
}

#[test]
fn check_does_not_run_overflow_and_run_stops_before_later_output() {
    let script =
        ScriptFile::new(b"show \"before\"\nset total to 9223372036854775807 + 1\nshow \"after\"\n");
    let checked = invoke("check", script.path(), b"");
    assert!(checked.status.success());
    assert!(String::from_utf8_lossy(&checked.stdout).contains("Check passed."));

    let run = invoke("run", script.path(), b"");
    assert!(!run.status.success());
    assert_eq!(run.stdout, b"before\n");
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("Line 2:"));
    assert!(stderr.contains("The result is too large."));
    assert!(stderr.contains("Steps completed: 1."));
    assert!(!stderr.contains("after"));
}

#[test]
fn source_loading_errors_do_not_echo_local_paths_and_utf8_is_checked() {
    let missing = ScriptFile::new(b"show \"temporary\"\n");
    let missing_path = missing.path().to_owned();
    drop(missing);
    let output = invoke("check", &missing_path, b"");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Could not find that program."));
    assert!(!stderr.contains(&missing_path.to_string_lossy().to_string()));

    let invalid_utf8 = ScriptFile::new(b"show \xff\n");
    let output = invoke("check", invalid_utf8.path(), b"");
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Could not read this program."));
    assert!(stderr.contains("UTF-8"));
    assert!(!stderr.contains(&invalid_utf8.path().to_string_lossy().to_string()));
}

#[test]
fn eof_fails_without_printing_a_success_result() {
    let script = ScriptFile::new(b"ask for a number as answer\nshow \"success\"\n");
    let output = invoke("run", script.path(), b"");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("answer: "));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Input ended."));
    assert!(!String::from_utf8_lossy(&output.stdout).contains("success"));
}

#[test]
fn reading_example_matches_two_sessions_and_zero_sessions() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/reading.vilok");
    let two_sessions = invoke("run", &path, b"2\n12\n18\n");
    assert!(two_sessions.status.success());
    let stdout = String::from_utf8_lossy(&two_sessions.stdout);
    assert!(stdout.contains("Reading minutes today:"));
    assert!(stdout.ends_with("30\n"));

    let no_sessions = invoke("run", &path, b"0\n");
    assert!(no_sessions.status.success());
    let stdout = String::from_utf8_lossy(&no_sessions.stdout);
    assert!(!stdout.contains("Minutes in session:"));
    assert!(stdout.contains("Reading minutes today:"));
    assert!(stdout.ends_with("0\n"));
}

#[test]
fn ai_quickstart_error_example_is_verified_and_correctable() {
    check_error(
        b"show Good morning\n",
        1,
        "Put multi-word text in double quotes, like 'show \"Hello there\"'.",
    );

    let script = ScriptFile::new(b"show \"Good morning\"\n");
    let output = invoke("run", script.path(), b"");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Good morning"));
}

/// Runs one command with a file as its input. Returns the result and how many
/// bytes of that file the command read.
fn invoke_with_input_file(command: &str, script: &ScriptFile, input: &[u8]) -> (Output, u64) {
    let input = ScriptFile::new(input);
    let mut file = fs::File::open(input.path()).unwrap();
    // The clone shares its read position with `file`, so reads by the command show here.
    let output = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .arg(command)
        .arg(script.path())
        .stdin(file.try_clone().unwrap())
        .output()
        .unwrap();
    (output, file.stream_position().unwrap())
}

/// Asserts that neither checking command runs the program, then runs it and
/// returns that result. Each test must show the run doing what the check did not.
fn check_without_running_then_run(source: &str, input: &[u8]) -> (Output, u64) {
    let script = ScriptFile::new(source.as_bytes());
    for (command, expected) in [
        ("check", "Check passed. No steps ran.\n"),
        ("diagnostics", "{\"diagnostics\":[],\"passed\":true}\n"),
    ] {
        let (output, bytes_read) = invoke_with_input_file(command, &script, input);
        assert_eq!(output.status.code(), Some(0), "{command}: {output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
        assert!(output.stderr.is_empty(), "{command}: {output:?}");
        assert_eq!(bytes_read, 0, "{command} read the program's input");
    }
    invoke_with_input_file("run", &script, input)
}

#[test]
fn check_does_not_show_output_from_main_steps_or_tasks() {
    let (run, _) = check_without_running_then_run(
        "show \"main step\"\ndo announce\ntask announce\nshow \"task step\"\nend task\n",
        b"",
    );
    assert_eq!(run.status.code(), Some(0));
    assert_eq!(run.stdout, b"main step\ntask step\n");
}

#[test]
fn check_does_not_prompt_or_read_answers() {
    let answers = b"Ada\n";
    let (run, bytes_read) =
        check_without_running_then_run("ask for text as name\nshow \"Hello\" with name\n", answers);
    assert_eq!(run.status.code(), Some(0));
    assert_eq!(run.stdout, b"name: Hello Ada\n");
    assert_eq!(bytes_read, answers.len() as u64);
}

#[test]
fn check_does_not_enter_an_endless_loop() {
    let (run, _) = check_without_running_then_run(
        "set going to yes\nrepeat while going is yes\nset going to yes\nend repeat\n",
        b"",
    );
    assert_eq!(run.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("one million steps"), "{stderr}");
}

#[test]
fn check_does_not_trigger_runtime_errors() {
    for (source, message) in [
        (
            "show \"before\"\nset people to 0\nset share to 30 / people\nshow \"after\"\n",
            "Line 3: You cannot divide by zero.",
        ),
        (
            "show \"before\"\nset scores to list of 4, 6\nshow item 3 of scores\nshow \"after\"\n",
            "Line 3:",
        ),
    ] {
        let (run, _) = check_without_running_then_run(source, b"");
        assert_eq!(run.status.code(), Some(1));
        assert_eq!(run.stdout, b"before\n");
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(stderr.contains(message), "{stderr}");
        assert!(stderr.contains("Steps completed: 2."), "{stderr}");
    }
}

#[cfg(feature = "candidate-tables")]
const TABLE_SCHEMA: &str = "set expenses to table\ncolumn item as text\ncolumn amount as number\ncolumn paid as boolean\nend table\n";

#[cfg(feature = "candidate-tables")]
#[test]
fn table_source_checker_names_columns_kinds_and_invalid_row_types() {
    for (statement, expected) in [
        (
            "show cell amuont of row 1 of expenses",
            "Unknown table column 'amuont' in 'expenses'",
        ),
        (
            "set cell paid_typo of row 1 of expenses to yes",
            "Unknown table column 'paid_typo' in 'expenses'",
        ),
        (
            "add row \"Tea\", \"wrong\", no to expenses",
            "Column 'amount' expects a number, got text.",
        ),
        (
            "add row 1, 2, no to expenses",
            "Column 'item' expects text, got a number.",
        ),
        (
            "add row \"Tea\", 2, \"no\" to expenses",
            "Column 'paid' expects a yes/no value, got text.",
        ),
        (
            "set cell amount of row 1 of expenses to yes",
            "Column 'amount' expects a number, got a yes/no value.",
        ),
        (
            "show cell amount of row \"first\" of expenses",
            "A row position in 'expenses' needs a number, got text.",
        ),
        (
            "set cell item of row yes of expenses to \"Tea\"",
            "A row position in 'expenses' needs a number, got a yes/no value.",
        ),
        (
            "remove row \"first\" from expenses",
            "A row position in 'expenses' needs a number, got text.",
        ),
        (
            "add row \"Tea\", 2 to expenses",
            "Table 'expenses' needs exactly 3 row values",
        ),
        (
            "add row \"Tea\", 2, yes, 7 to expenses",
            "Table 'expenses' needs exactly 3 row values",
        ),
    ] {
        let source = format!("{TABLE_SCHEMA}{statement}\n");
        check_error(source.as_bytes(), 6, expected);
        let play = vilok::web::play::run(&source, "", 4096);
        assert!(!play.ok, "{statement}");
        assert!(play.output.is_empty(), "{statement}");
        assert!(play.message.contains(expected), "{}", play.message);
        let script = ScriptFile::new(source.as_bytes());
        let run = invoke("run", script.path(), b"");
        assert!(!run.status.success());
        assert!(run.stdout.is_empty());
        assert!(String::from_utf8_lossy(&run.stderr).contains(expected));
    }
}

#[cfg(feature = "candidate-tables")]
#[test]
fn table_source_row_diagnostic_reports_runtime_bounds_and_preserves_recovery() {
    let populated = format!(
        "{TABLE_SCHEMA}add row \"Tea\", 12.5, no to expenses\nadd row \"Coffee\", 30, yes to expenses\n"
    );
    for (base, statement, expected, line) in [
        (
            TABLE_SCHEMA,
            "show cell amount of row 1 of expenses",
            "row 1 is outside the table; this table has no rows yet.",
            6,
        ),
        (
            populated.as_str(),
            "show cell amount of row 0 of expenses",
            "row 0 is outside the table; valid rows are 1 through 2.",
            8,
        ),
        (
            populated.as_str(),
            "set cell amount of row -1 of expenses to 99",
            "row -1 is outside the table; valid rows are 1 through 2.",
            8,
        ),
        (
            populated.as_str(),
            "remove row 3 from expenses",
            "row 3 is outside the table; valid rows are 1 through 2.",
            8,
        ),
        (
            populated.as_str(),
            "show cell amount of row 1.5 of expenses",
            "row 1.5 is outside the table; valid rows are 1 through 2.",
            8,
        ),
    ] {
        let source = format!("{base}{statement}\n");
        let script = ScriptFile::new(source.as_bytes());
        let check = invoke("check", script.path(), b"");
        assert!(check.status.success(), "{statement}");
        let run = invoke("run", script.path(), b"");
        assert!(!run.status.success(), "{statement}");
        assert!(run.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(stderr.contains(&format!("Line {line}:")), "{stderr}");
        assert!(stderr.contains(expected), "{stderr}");
        assert!(
            stderr.contains("Use a positive whole-number row position."),
            "{stderr}"
        );
        let play = vilok::web::play::run(&source, "", 4096);
        assert!(!play.ok, "{statement}");
        assert!(play.output.is_empty());
        assert!(play.message.contains(expected), "{}", play.message);
        assert!(
            play.message
                .contains("Use a positive whole-number row position."),
            "{}",
            play.message
        );
        let recovered = format!(
            "{base}try\n{statement}\notherwise\nshow \"recovered\"\nend try\nshow rows of expenses\n"
        );
        let play = vilok::web::play::run(&recovered, "", 4096);
        assert!(play.ok, "{}", play.message);
        let expected = if base == TABLE_SCHEMA {
            b"recovered\n0\n"
        } else {
            b"recovered\n2\n"
        };
        assert_eq!(play.output, expected);
    }
}

#[cfg(feature = "candidate-tables")]
#[test]
fn table_diagnostics_omit_long_or_non_identifier_tokens() {
    let long = "a".repeat(10_000);
    for source in [
        format!("{TABLE_SCHEMA}show cell {long} of row 1 of expenses"),
        format!("{TABLE_SCHEMA}show cell \"private text\" of row 1 of expenses"),
        format!(
            "set {long} to table\ncolumn item as text\nend table\nshow cell missing of row 1 of {long}"
        ),
    ] {
        let script = ScriptFile::new(source.as_bytes());
        let checked = invoke("check", script.path(), b"");
        assert!(!checked.status.success());
        let stderr = String::from_utf8_lossy(&checked.stderr);
        assert!(stderr.contains("<name omitted>"), "{stderr}");
        assert!(stderr.len() < 256, "diagnostic length: {}", stderr.len());
        assert!(!stderr.contains(&long));
        assert!(!stderr.contains("private text"));
        let play = vilok::web::play::run(&source, "", 4096);
        assert!(!play.ok);
        assert!(
            play.message.len() < 256,
            "playground diagnostic length: {}",
            play.message.len()
        );
        assert!(play.message.contains("<name omitted>"), "{}", play.message);
    }
}
