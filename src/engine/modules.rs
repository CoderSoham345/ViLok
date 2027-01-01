//! Candidate named modules: the host names each source, never a program.
//!
//! This is in-memory linking only. Nothing here reads a file, looks for other
//! sources or grants a permission.

use super::*;
use std::cell::OnceCell;

/// What a build without the candidate says when a host chooses a module.
pub const MODULES_ARE_OPT_IN: &str = "Named modules are an opt-in candidate, not an approved feature. Build ViLok with '--features candidate-modules' to try them. No steps ran.";

/// One task-only source and the name the host chose for it.
#[derive(Clone, Copy)]
pub struct Module<'a> {
    pub name: &'a str,
    pub source: &'a str,
}

/// An entry program, extra task sources that share its names, and named modules.
///
/// Keep this value while its checked program is in use: it owns the full task
/// names, like `money.total`, that the program borrows.
pub struct ModuleProject<'a> {
    source: &'a str,
    task_sources: Vec<&'a str>,
    modules: Vec<Module<'a>>,
    full_names: OnceCell<Vec<String>>,
}

impl<'a> ModuleProject<'a> {
    /// Modules are sorted by name, so the order a host lists them never matters.
    pub fn new(source: &'a str, task_sources: Vec<&'a str>, mut modules: Vec<Module<'a>>) -> Self {
        modules.sort_by_key(|module| module.name);
        Self {
            source,
            task_sources,
            modules,
            full_names: OnceCell::new(),
        }
    }

    /// Checks the whole project before any step runs.
    ///
    /// Error lines count the entry source, then the task sources in order, then
    /// the modules sorted by name. One source budget covers every source.
    pub fn check(&self, budgets: &Budgets) -> Result<Program<'_>, String> {
        if self.modules.is_empty() {
            return check_project_with_budgets(self.source, &self.task_sources, budgets);
        }
        check_module_names(self.modules.iter().map(|module| module.name))?;
        if self.task_sources.len() + self.modules.len() > MAX_PROJECT_TASK_FILES {
            return Err(format!(
                "Choose at most {MAX_PROJECT_TASK_FILES} task files and modules in total. No steps ran."
            ));
        }
        check_total_source(
            std::iter::once(self.source)
                .chain(self.task_sources.iter().copied())
                .chain(self.modules.iter().map(|module| module.source)),
            budgets,
        )?;
        parser::check_project(self.source, &self.task_sources, Some(self))
    }

    pub(super) fn modules(&self) -> &[Module<'a>] {
        &self.modules
    }

    /// Owns one full name per task. The sources never change, so a second check
    /// lists the same tasks in the same order and reuses the first names.
    pub(super) fn full_names<'t>(
        &self,
        tasks: impl Iterator<Item = (Option<usize>, &'t str)>,
    ) -> &[String] {
        self.full_names.get_or_init(|| {
            tasks
                .map(|(module, task)| match module {
                    Some(index) => format!("{}.{task}", self.modules[index].name),
                    None => task.to_owned(),
                })
                .collect()
        })
    }
}

/// Checks the names a host chose, before it needs to read any module.
pub fn check_module_names<'n>(names: impl Iterator<Item = &'n str>) -> Result<(), String> {
    let mut names: Vec<_> = names.collect();
    if !names.is_empty() && !cfg!(feature = "candidate-modules") {
        return Err(MODULES_ARE_OPT_IN.into());
    }
    names.sort_unstable();
    for (index, name) in names.iter().enumerate() {
        if library::enabled_groups().contains(name) {
            return Err(format!(
                "'{name}' is a built-in library group, so it cannot be a module name. Choose a name like 'my_{name}'. No steps ran."
            ));
        }
        if !parser::is_valid_name(name) || name.len() > 64 {
            return Err(format!(
                "{name:?} cannot be a module name. Choose a lowercase name like 'money' or 'trip_costs' that is not a reserved word. No steps ran."
            ));
        }
        if names[..index].contains(name) {
            return Err(format!(
                "Module '{name}' was chosen more than once. Give each module its own name. No steps ran."
            ));
        }
    }
    Ok(())
}
