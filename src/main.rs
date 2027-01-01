use vilok::budget::{self, Budgets, SourceError};
use vilok::engine;

use std::{
    collections::HashSet,
    env,
    ffi::OsString,
    fs, io,
    path::{Component, Path, PathBuf},
    process::ExitCode,
};

const USAGE: &str = "Commands: 'vilok demo', 'vilok check price.vilok', 'vilok diagnostics price.vilok' and 'vilok run price.vilok'.";

fn json_string(value: &str) -> String {
    let mut escaped = String::from("\"");
    for character in value.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            character if character.is_control() => {
                use std::fmt::Write;
                let _ = write!(escaped, "\\u{:04x}", character as u32);
            }
            character => escaped.push(character),
        }
    }
    escaped.push('"');
    escaped
}

fn diagnostic_json(source: &str, message: &str) -> String {
    let line = message
        .strip_prefix("Line ")
        .and_then(|rest| rest.split_once(':'))
        .and_then(|(line, _)| line.parse::<usize>().ok())
        .unwrap_or(1);
    let excerpt = source
        .lines()
        .nth(line.saturating_sub(1))
        .unwrap_or("")
        .trim();
    let message = message.strip_suffix(" No steps ran.").unwrap_or(message);
    format!(
        "{{\"diagnostics\":[{{\"line\":{line},\"message\":{},\"source\":{}}}],\"passed\":false}}",
        json_string(message),
        json_string(excerpt),
    )
}

fn read_source(path: &Path, budgets: &Budgets) -> Result<String, String> {
    // The caller grants access to this one source file on the command line.
    // No path from within the script can reach this function.
    if path.extension().is_none_or(|ext| ext != "vilok") {
        return Err("Choose a program file ending in .vilok.".into());
    }
    // Open once, then bound the read. File metadata is never trusted for size,
    // so a file that grows after a check cannot bypass the budget.
    let file = fs::File::open(path).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            "Could not find that program. Check the file name and folder.".into()
        } else {
            format!(
                "Could not read this program. Check that you can open it and that it is saved as UTF-8 text. ({error})"
            )
        }
    })?;
    budget::read_source(file, budgets).map_err(|error| match error {
        SourceError::TooLarge { .. } => error.to_string(),
        SourceError::InvalidUtf8 => {
            "Could not read this program. Check that you can open it and that it is saved as UTF-8 text."
                .into()
        }
        SourceError::Io(error) => format!(
            "Could not read this program. Check that you can open it and that it is saved as UTF-8 text. ({error})"
        ),
    })
}

struct SourceFile {
    /// The name chosen with '--module'; the entry and task files have none.
    module: Option<String>,
    path: PathBuf,
    text: String,
}

struct ProjectInput {
    entry: SourceFile,
    /// Task files in argument order, then modules sorted by name.
    tasks: Vec<SourceFile>,
}

impl ProjectInput {
    fn files(&self) -> impl Iterator<Item = &SourceFile> {
        std::iter::once(&self.entry).chain(self.tasks.iter())
    }

    fn locate(&self, mut line: usize) -> Option<(&SourceFile, usize)> {
        for file in self.files() {
            let count = file.text.trim_start_matches('\u{feff}').lines().count();
            if line <= count && line > 0 {
                return Some((file, line));
            }
            line = line.saturating_sub(count);
        }
        None
    }

    fn linked(&self) -> engine::ModuleProject<'_> {
        let mut tasks = Vec::new();
        let mut modules = Vec::new();
        for file in &self.tasks {
            match &file.module {
                Some(name) => modules.push(engine::Module {
                    name,
                    source: &file.text,
                }),
                None => tasks.push(file.text.as_str()),
            }
        }
        engine::ModuleProject::new(&self.entry.text, tasks, modules)
    }

    fn diagnostic_json(&self, message: &str) -> String {
        if self.tasks.is_empty() {
            return diagnostic_json(&self.entry.text, message);
        }
        let (file, line) = diagnostic_line(message)
            .and_then(|(line, _)| self.locate(line))
            .unwrap_or((&self.entry, 1));
        let excerpt = file
            .text
            .trim_start_matches('\u{feff}')
            .lines()
            .nth(line.saturating_sub(1))
            .unwrap_or("")
            .trim();
        let detail = diagnostic_line(message).map_or(message, |(_, why)| why);
        let detail = detail.strip_suffix(" No steps ran.").unwrap_or(detail);
        format!(
            "{{\"diagnostics\":[{{\"file\":{},\"line\":{line},\"message\":{},\"source\":{}}}],\"passed\":false}}",
            json_string(&file.path.to_string_lossy()),
            json_string(detail),
            json_string(excerpt),
        )
    }

    fn error(&self, message: String) -> String {
        if self.tasks.is_empty() {
            return message;
        }
        let mut result = message;
        // Keep the original engine diagnostic (including nested task-call
        // failures) intact, and give a complete mapping for its line numbers.
        use std::fmt::Write;
        let mut preceding = 0;
        result.push_str("\nProject line map:");
        for file in self.files() {
            let count = file.text.trim_start_matches('\u{feff}').lines().count();
            if count != 0 {
                let _ = write!(
                    result,
                    "\n  {}–{}: {:?}",
                    preceding + 1,
                    preceding + count,
                    file.path
                );
                if let Some(name) = &file.module {
                    let _ = write!(result, " (module '{name}')");
                }
            }
            preceding += count;
        }
        result
    }
}

fn diagnostic_line(message: &str) -> Option<(usize, &str)> {
    let (line, why) = message.strip_prefix("Line ")?.split_once(':')?;
    Some((line.parse().ok()?, why.trim_start()))
}

fn project_input(
    entry: PathBuf,
    mut args: impl Iterator<Item = OsString>,
    budgets: &Budgets,
) -> Result<ProjectInput, String> {
    let mut task_paths = Vec::new();
    while let Some(flag) = args.next() {
        let (module, path) = if flag == "--tasks" {
            (None, PathBuf::from(args.next().ok_or(USAGE)?))
        } else if flag == "--module" {
            if !cfg!(feature = "candidate-modules") {
                return Err(engine::MODULES_ARE_OPT_IN.into());
            }
            let choice = args.next();
            let (name, path) = choice
                .as_deref()
                .and_then(|choice| choice.to_str()?.split_once('='))
                .ok_or("Write a module like '--module money=tasks/money.vilok'.")?;
            (Some(name.to_owned()), PathBuf::from(path))
        } else {
            return Err(USAGE.into());
        };
        if path.extension().is_none_or(|ext| ext != "vilok")
            || path
                .components()
                .any(|component| !matches!(component, Component::Normal(_) | Component::CurDir))
        {
            return Err("Choose a relative .vilok task file inside the entry program's folder, without '..'.".into());
        }
        if task_paths.len() == engine::MAX_PROJECT_TASK_FILES {
            let files = if module.is_some() {
                "task files and modules in total"
            } else {
                "task files"
            };
            return Err(format!(
                "Choose at most {} {files}. No steps ran.",
                engine::MAX_PROJECT_TASK_FILES
            ));
        }
        task_paths.push((module, path));
    }
    // Task files keep their argument order; the order of modules never matters.
    task_paths.sort_by(|(left, _), (right, _)| left.cmp(right));
    engine::check_module_names(task_paths.iter().filter_map(|(name, _)| name.as_deref()))?;

    if task_paths.is_empty() {
        let entry_text = read_source(&entry, budgets)?;
        return Ok(ProjectInput {
            entry: SourceFile {
                module: None,
                path: entry,
                text: entry_text,
            },
            tasks: Vec::new(),
        });
    }

    if entry.extension().is_none_or(|ext| ext != "vilok") {
        return Err("Choose a program file ending in .vilok.".into());
    }

    // Paths come solely from trusted command-line arguments: a script cannot
    // select files or request access. Restrict the explicit composition to a
    // single project folder; no traversal or automatic dependency discovery.
    let parent = entry
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let root =
        fs::canonicalize(parent).map_err(|_| "Could not locate the entry program's folder.")?;
    let entry_path = fs::canonicalize(&entry).map_err(|_| "Could not locate the entry program.")?;
    if !entry_path.starts_with(&root)
        || !fs::metadata(&entry_path).is_ok_and(|metadata| metadata.is_file())
    {
        return Err("The entry program must be a regular file inside its project folder.".into());
    }
    let entry_text = read_source(&entry_path, budgets)?;
    let mut seen = HashSet::from([entry_path]);
    let mut remaining = budgets.source_bytes - entry_text.len();
    let mut tasks = Vec::new();
    for (module, path) in task_paths {
        let (label, start) = match &module {
            Some(name) => (format!("module '{name}'"), format!("Module '{name}'")),
            None => ("task".into(), "Task".into()),
        };
        let resolved = fs::canonicalize(root.join(&path))
            .map_err(|_| format!("Could not locate {label} file {path:?}."))?;
        if !resolved.starts_with(&root)
            || !fs::metadata(&resolved).is_ok_and(|metadata| metadata.is_file())
        {
            return Err(format!(
                "{start} file {path:?} must be a regular file inside the project folder."
            ));
        }
        if !seen.insert(resolved.clone()) {
            return Err(format!("{start} file {path:?} has already been selected."));
        }
        let partial_budget = Budgets {
            source_bytes: remaining,
            ..budgets.clone()
        };
        let text = read_source(&resolved, &partial_budget).map_err(|error| {
            format!(
                "{start} file {path:?}: {error} Combined source budget: {}.",
                budget::format_bytes(budgets.source_bytes)
            )
        })?;
        remaining -= text.len();
        tasks.push(SourceFile { module, path, text });
    }
    Ok(ProjectInput {
        entry: SourceFile {
            module: None,
            path: entry,
            text: entry_text,
        },
        tasks,
    })
}

fn cli() -> Result<(), String> {
    let budgets = Budgets::default();
    let mut args = env::args_os().skip(1);
    let command = args.next();
    let command = match command.as_deref().and_then(|s| s.to_str()) {
        Some("run") => "run",
        Some("check") => "check",
        Some("diagnostics") => "diagnostics",
        Some("demo") if args.len() == 0 => {
            return engine::check(include_str!("../examples/quiz.vilok"))?
                .run(&mut io::stdin().lock(), &mut io::stdout().lock());
        }
        Some("demo") => return Err(USAGE.into()),
        Some("--help" | "-h") => {
            println!(
                "ViLok {}\nCommands:\n  demo\n  check <file.vilok>\n  diagnostics <file.vilok>\n  run <file.vilok>\nAdd --tasks <relative/file.vilok> after a program path (repeat for additional task files).",
                env!("CARGO_PKG_VERSION")
            );
            if cfg!(feature = "candidate-modules") {
                println!(
                    "Candidate: add --module <name>=<relative/file.vilok> to call its tasks as name.task (repeat for more modules)."
                );
            }
            return Ok(());
        }
        Some("chek") => {
            let file = args.next();
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            // Only suggest a command that can safely be pasted into a shell.
            let example = file
                .as_deref()
                .and_then(|s| s.to_str())
                .filter(|s| {
                    s.ends_with(".vilok")
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
                })
                .unwrap_or("file.vilok");
            return Err(format!(
                "Unknown command 'chek'. Try 'vilok check {example}'."
            ));
        }
        Some(_) => return Err(format!("Unknown command. {USAGE}")),
        _ => return Err(USAGE.into()),
    };
    let entry = PathBuf::from(args.next().ok_or(USAGE)?);
    let project = project_input(entry, args, &budgets)?;
    let linked = project.linked();
    let checked = linked.check(&budgets);
    if command == "diagnostics" {
        match checked {
            Ok(_) => println!("{{\"diagnostics\":[],\"passed\":true}}"),
            Err(message) => println!("{}", project.diagnostic_json(&message)),
        }
        return Ok(());
    }
    let program = checked.map_err(|message| project.error(message))?;
    if command == "run" {
        program
            .run_with_budgets(&mut io::stdin().lock(), &mut io::stdout().lock(), &budgets)
            .map_err(|message| project.error(message))?;
    } else {
        println!("Check passed. No steps ran.");
        for file in &project.tasks {
            match &file.module {
                Some(name) => println!("Included module '{name}': {:?}", file.path),
                None => println!("Included task file: {:?}", file.path),
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match cli() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
