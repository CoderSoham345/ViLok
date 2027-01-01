#![forbid(unsafe_code)]

use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use vilok::{budget::Budgets, engine};

struct Fixture {
    root: PathBuf,
    files: Vec<PathBuf>,
}

impl Fixture {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);
        let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "vilok-project-{}-{unique}-{serial}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        Self {
            root,
            files: Vec::new(),
        }
    }

    fn write(&mut self, name: &str, source: &str) {
        let path = self.root.join(name);
        fs::write(&path, source).unwrap();
        self.files.push(path);
    }

    fn cli(&self, command: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_vilok"))
            .arg(command)
            .arg(self.root.join("entry.vilok"))
            .args(args)
            .output()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for path in &self.files {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(&self.root);
    }
}

fn message(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn engine_error(entry: &str, files: &[&str], budgets: &Budgets) -> String {
    match engine::check_project_with_budgets(entry, files, budgets) {
        Ok(_) => panic!("expected project check to fail"),
        Err(message) => message,
    }
}

#[test]
fn native_cli_runs_the_multi_file_budget_example() {
    let entry = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/multi-file-budget/main.vilok");
    let args = [
        "--tasks",
        "tasks/budget.vilok",
        "--tasks",
        "tasks/ratio.vilok",
    ];
    let check = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .arg("check")
        .arg(&entry)
        .args(args)
        .output()
        .unwrap();
    assert!(check.status.success(), "{}", message(&check));
    let text = String::from_utf8(check.stdout).unwrap();
    assert!(text.contains("Included task file:"));
    let run = Command::new(env!("CARGO_BIN_EXE_vilok"))
        .arg("run")
        .arg(entry)
        .args(args)
        .output()
        .unwrap();
    assert!(run.status.success(), "{}", message(&run));
    assert_eq!(run.stdout, b"Spent: 70\nRemaining: 30\nUsed (%): 70\n");
}

#[test]
fn in_memory_project_executes_cross_file_tasks_with_bom_and_crlf() {
    let entry = "\u{feff}set result to triple using 14\r\nshow result";
    let triple = "\u{feff}task triple using n as number\r\nset result to multiply_three using n\r\ngive back result\r\nend task\r\n";
    let helper = "task multiply_three using value as number\ngive back value * 3\nend task";
    let program =
        engine::check_project_with_budgets(entry, &[triple, helper], &Budgets::default()).unwrap();
    let mut out = Vec::new();
    program.run(&mut Cursor::new(b""), &mut out).unwrap();
    assert_eq!(out, b"42\n");
}

#[test]
fn incomplete_task_cannot_cross_file_boundary_and_top_level_steps_are_rejected() {
    let mut fixture = Fixture::new();
    fixture.write("entry.vilok", "show 1");
    fixture.write("broken.vilok", "task unfinished\nshow 2");
    fixture.write("extra.vilok", "end task");
    let out = fixture.cli(
        "run",
        &["--tasks", "broken.vilok", "--tasks", "extra.vilok"],
    );
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(message(&out).contains("Close this task"));

    let helper = "note No independent effects\nshow 9";
    let error = engine_error("show 1", &[helper], &Budgets::default());
    assert!(error.contains("Line 3:"));
    assert!(error.contains("only tasks and notes"));
}

#[test]
fn duplicate_tasks_and_cross_file_cycles_fail_before_execution() {
    let entry = "show 1";
    let one = "task first_task\nset value to next_task\ngive back value\nend task";
    let two = "task next_task\nset value to first_task\ngive back value\nend task";
    let error = engine_error(entry, &[one, two], &Budgets::default());
    assert!(error.contains("Recursive task calls"), "{error}");
    let error = engine_error(entry, &[one, one], &Budgets::default());
    assert!(error.contains("defined more than once"), "{error}");
}

#[test]
fn combined_source_budget_is_checked_before_parsing_and_task_count_is_shared() {
    let entry = "show 1";
    let helper = "note shared budget";
    let mut budgets = Budgets {
        source_bytes: entry.len() + helper.len(),
        ..Budgets::default()
    };
    assert!(engine::check_project_with_budgets(entry, &[helper], &budgets).is_ok());
    budgets.source_bytes -= 1;
    assert!(engine_error(entry, &[helper], &budgets).contains("larger than"));
    let tasks = (0..65)
        .map(|index| format!("task task_{index}\nshow 1\nend task\n"))
        .collect::<Vec<_>>();
    let entry = tasks[..32].concat();
    let helpers = tasks[32..].concat();
    assert!(engine_error(&entry, &[&helpers], &Budgets::default()).contains("at most 64 tasks"));
    let many = vec![""; engine::MAX_PROJECT_TASK_FILES + 1];
    assert!(engine_error("show 1", &many, &Budgets::default()).contains("task files"));
}

#[test]
fn cli_project_diagnostics_identifies_local_helper_file_line() {
    let mut fixture = Fixture::new();
    fixture.write("entry.vilok", "show 1\n");
    fixture.write("helper.vilok", "\u{feff}note helper\r\nshow 2");
    let out = fixture.cli("diagnostics", &["--tasks", "helper.vilok"]);
    assert!(out.status.success(), "{}", message(&out));
    let json = String::from_utf8(out.stdout).unwrap();
    assert!(json.contains("\"file\":\"helper.vilok\""), "{json}");
    assert!(json.contains("\"line\":2"), "{json}");
    assert!(json.contains("\"source\":\"show 2\""), "{json}");
    assert!(json.contains("\"passed\":false"), "{json}");
}

#[test]
fn cli_accepts_only_explicit_relative_task_paths_and_rejects_duplicate_files() {
    let mut fixture = Fixture::new();
    fixture.write("entry.vilok", "show 1");
    fixture.write("helper.vilok", "note helper");
    let helper_path = fixture.root.join("helper.vilok");
    for args in [
        vec!["--tasks", "../helper.vilok"],
        vec!["--tasks", helper_path.to_str().unwrap()],
        vec!["--tasks", "not-a-vilok.txt"],
        vec!["--tasks", "helper.vilok", "--tasks", "./helper.vilok"],
        vec!["--tasks", "entry.vilok"],
        vec!["--tasks"],
    ] {
        let out = fixture.cli("run", &args);
        assert!(!out.status.success(), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
}

#[test]
fn cli_stops_before_evaluating_if_total_project_source_exceeds_budget() {
    let mut fixture = Fixture::new();
    fixture.write("entry.vilok", "show 1");
    fixture.write("a.vilok", &" ".repeat(600_000));
    fixture.write("b.vilok", &" ".repeat(600_000));
    let out = fixture.cli("run", &["--tasks", "a.vilok", "--tasks", "b.vilok"]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(message(&out).contains("Combined source budget: 1 MiB"));
}

#[test]
fn cli_multi_file_entry_must_be_a_regular_file_before_source_read() {
    let mut fixture = Fixture::new();
    fixture.write("helper.vilok", "note helper");
    let entry = fixture.root.join("entry.vilok");
    fs::create_dir(&entry).unwrap();
    let out = fixture.cli("run", &["--tasks", "helper.vilok"]);
    fs::remove_dir(&entry).unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(
        message(&out).contains("entry program must be a regular file"),
        "{}",
        message(&out)
    );
}

#[cfg(unix)]
#[test]
fn cli_multi_file_entry_cannot_resolve_outside_project_folder() {
    let mut project = Fixture::new();
    let mut other = Fixture::new();
    project.write("helper.vilok", "note helper");
    other.write("outside.vilok", "show 9");
    let entry = project.root.join("entry.vilok");
    std::os::unix::fs::symlink(other.root.join("outside.vilok"), &entry).unwrap();
    project.files.push(entry);
    let out = project.cli("run", &["--tasks", "helper.vilok"]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(
        message(&out).contains("inside its project folder"),
        "{}",
        message(&out)
    );
}
