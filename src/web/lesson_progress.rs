use std::collections::BTreeSet;
use std::fmt;

use super::content::{EXAMPLES, Example, LESSONS, Lesson};

#[derive(Clone, Copy)]
pub enum ProgramSelection {
    Example(&'static Example),
    Lesson(&'static Lesson),
    Free,
}

impl fmt::Debug for ProgramSelection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Example(example) => f.debug_tuple("Example").field(&example.id).finish(),
            Self::Lesson(lesson) => f.debug_tuple("Lesson").field(&lesson.id).finish(),
            Self::Free => f.write_str("Free"),
        }
    }
}

impl PartialEq for ProgramSelection {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Example(a), Self::Example(b)) => a.id == b.id,
            (Self::Lesson(a), Self::Lesson(b)) => a.id == b.id,
            (Self::Free, Self::Free) => true,
            _ => false,
        }
    }
}

impl Eq for ProgramSelection {}

impl ProgramSelection {
    pub fn default_program() -> Self {
        Self::Example(&EXAMPLES[0])
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Example(example) => example.code,
            Self::Lesson(lesson) => lesson.code,
            Self::Free => "",
        }
    }

    pub fn default_input(self) -> &'static str {
        match self {
            Self::Example(example) => example.default_input,
            Self::Lesson(lesson) => lesson.default_input,
            Self::Free => "",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Example(example) => example.title,
            Self::Lesson(lesson) => lesson.title,
            Self::Free => "Free editor",
        }
    }

    pub fn file_stem(self) -> String {
        match self {
            Self::Example(example) => example.id.into(),
            Self::Lesson(lesson) => format!("lesson-{}", lesson.id),
            Self::Free => "free-editor".into(),
        }
    }

    pub fn encode(self) -> String {
        match self {
            Self::Example(example) => format!("example:{}", example.id),
            Self::Lesson(lesson) => format!("lesson:{}", lesson.id),
            Self::Free => "free".into(),
        }
    }

    pub fn decode(raw: &str) -> Option<Self> {
        if raw == "free" {
            return Some(Self::Free);
        }
        if let Some(id) = raw.strip_prefix("example:") {
            return EXAMPLES
                .iter()
                .find(|example| example.id == id)
                .map(Self::Example);
        }
        if let Some(id) = raw.strip_prefix("lesson:") {
            let parsed = id.parse::<u32>().ok()?;
            return find_lesson(parsed).map(Self::Lesson);
        }
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LessonNav {
    pub id: u32,
    pub position: usize,
    pub total: usize,
    pub prev_id: Option<u32>,
    pub next_id: Option<u32>,
    pub is_done: bool,
    pub completed: usize,
}

pub fn find_lesson(id: u32) -> Option<&'static Lesson> {
    LESSONS.iter().find(|lesson| lesson.id == id)
}

pub fn count_completed(done: &BTreeSet<u32>) -> usize {
    LESSONS
        .iter()
        .filter(|lesson| done.contains(&lesson.id))
        .count()
}

pub fn lesson_nav(lesson_id: u32, done: &BTreeSet<u32>) -> Option<LessonNav> {
    let index = LESSONS.iter().position(|lesson| lesson.id == lesson_id)?;
    let prev_id = index.checked_sub(1).map(|i| LESSONS[i].id);
    let next_id = LESSONS.get(index + 1).map(|lesson| lesson.id);
    Some(LessonNav {
        id: lesson_id,
        position: index + 1,
        total: LESSONS.len(),
        prev_id,
        next_id,
        is_done: done.contains(&lesson_id),
        completed: count_completed(done),
    })
}

pub fn resume_lesson_id(done: &BTreeSet<u32>, last_lesson_id: Option<u32>) -> u32 {
    if let Some(id) = last_lesson_id
        && find_lesson(id).is_some()
    {
        return id;
    }
    LESSONS
        .iter()
        .find(|lesson| !done.contains(&lesson.id))
        .unwrap_or(&LESSONS[0])
        .id
}

pub fn toggle_lesson(done: &mut BTreeSet<u32>, lesson_id: u32) -> bool {
    if find_lesson(lesson_id).is_none() {
        return false;
    }
    if !done.remove(&lesson_id) {
        done.insert(lesson_id);
        true
    } else {
        false
    }
}

pub fn clear_progress(done: &mut BTreeSet<u32>) {
    done.clear();
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestorePlan {
    pub selection: ProgramSelection,
    pub code: String,
    pub input: &'static str,
    pub dirty: bool,
    pub from_saved_draft: bool,
    pub status_message: String,
}

pub fn plan_startup(
    query_example: Option<&str>,
    query_lesson: Option<&str>,
    stored_program: Option<&str>,
    autosave: bool,
    stored_draft: Option<&str>,
) -> RestorePlan {
    if let Some(example) =
        query_example.and_then(|id| EXAMPLES.iter().find(|example| example.id == id))
    {
        return fresh_plan(ProgramSelection::Example(example));
    }
    if let Some(lesson) = query_lesson
        .and_then(|id| id.parse::<u32>().ok())
        .and_then(find_lesson)
    {
        return fresh_plan(ProgramSelection::Lesson(lesson));
    }

    if let Some(selection) = stored_program.and_then(ProgramSelection::decode) {
        if autosave && let Some(draft) = stored_draft {
            if selection == ProgramSelection::Free {
                let dirty = !draft.is_empty();
                return RestorePlan {
                    selection,
                    code: draft.to_owned(),
                    input: "",
                    dirty,
                    from_saved_draft: dirty,
                    status_message: if dirty {
                        "Restored your saved free-editor draft. Click Run to execute.".into()
                    } else {
                        "Free editor ready. Write ViLok code or pick a lesson.".into()
                    },
                };
            }
            if draft != selection.code() {
                return RestorePlan {
                    selection,
                    code: draft.to_owned(),
                    input: selection.default_input(),
                    dirty: true,
                    from_saved_draft: true,
                    status_message: format!(
                        "Restored your saved draft for \"{}\". Click Run to execute.",
                        selection.title()
                    ),
                };
            }
        }
        return fresh_plan(selection);
    }

    let selection = ProgramSelection::default_program();
    if autosave && let Some(draft) = stored_draft.filter(|d| !d.is_empty()) {
        return RestorePlan {
            selection,
            code: draft.to_owned(),
            input: selection.default_input(),
            dirty: draft != selection.code(),
            from_saved_draft: true,
            status_message: "Restored your saved draft. Click Run to execute.".into(),
        };
    }

    fresh_plan(selection)
}

fn fresh_plan(selection: ProgramSelection) -> RestorePlan {
    let status_message = if selection == ProgramSelection::Free {
        "Free editor ready. Write ViLok code or pick a lesson.".into()
    } else {
        format!("Loaded \"{}\". Click Check or Run.", selection.title())
    };
    RestorePlan {
        selection,
        code: selection.code().to_owned(),
        input: selection.default_input(),
        dirty: false,
        from_saved_draft: false,
        status_message,
    }
}
