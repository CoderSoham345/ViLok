//! Proposal only: bounded transactional undo and redo for headless GUI state.
//!
//! This isolated prototype for issue #411 is not linked by the ViLok runtime. It
//! adds no syntax, window behaviour, dependency, host permission or storage;
//! everything lives in memory and is dropped with the [`History`] value.
//!
//! State is a set of named text fields. One command may change several fields,
//! and it applies completely or not at all. A call that returns an error leaves
//! the fields, both history stacks and the remaining work exactly as they were.

use std::collections::BTreeMap;

/// Maximum number of fields the state may hold.
pub const MAX_FIELDS: usize = 64;
/// Maximum number of changes in one command.
pub const MAX_CHANGES: usize = 16;
/// Maximum UTF-8 bytes in one field name.
pub const MAX_NAME_BYTES: usize = 64;
/// Maximum UTF-8 bytes in one field value.
pub const MAX_VALUE_BYTES: usize = 1024;
/// Largest history size a host may ask for.
pub const MAX_HISTORY: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Commands kept for undo and redo together. The oldest is evicted first.
    /// Zero keeps no history.
    pub history: usize,
    /// Total work units for the lifetime of one [`History`].
    ///
    /// Each change in a command, undo or redo costs one unit plus the byte
    /// length of the value it writes. Removing a field writes no bytes.
    pub work: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change<'a> {
    Set { name: &'a str, value: &'a str },
    Remove { name: &'a str },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    HistoryLimitTooLarge,
    TooManyChanges,
    TooManyFields,
    InvalidName,
    ValueTooLong,
    /// A command or the initial state names the same field twice.
    DuplicateName,
    /// A command removes a field that does not exist.
    UnknownName,
    /// The command would leave every field as it already is.
    NoChange,
    NothingToUndo,
    NothingToRedo,
    /// The operation costs more work than remains. A cheaper one may still fit.
    WorkExhausted,
}

/// One field before and after a command. `None` means the field is absent.
#[derive(Debug)]
struct Delta {
    name: String,
    before: Option<String>,
    after: Option<String>,
}

#[derive(Debug)]
pub struct History {
    fields: BTreeMap<String, String>,
    /// Oldest command first.
    undo: Vec<Vec<Delta>>,
    /// Most recently undone command last.
    redo: Vec<Vec<Delta>>,
    history_limit: usize,
    work_left: usize,
}

fn check_name(name: &str) -> Result<(), Error> {
    if name.is_empty() || name.len() > MAX_NAME_BYTES {
        return Err(Error::InvalidName);
    }
    Ok(())
}

fn check_value(value: &str) -> Result<(), Error> {
    if value.len() > MAX_VALUE_BYTES {
        return Err(Error::ValueTooLong);
    }
    Ok(())
}

fn cost<'a>(written: impl Iterator<Item = Option<&'a str>>) -> usize {
    written.map(|value| 1 + value.map_or(0, str::len)).sum()
}

fn write(fields: &mut BTreeMap<String, String>, name: &str, value: Option<&str>) {
    match value {
        Some(value) => {
            fields.insert(name.to_owned(), value.to_owned());
        }
        None => {
            fields.remove(name);
        }
    }
}

impl History {
    /// The initial fields are the starting state. They cost no work and cannot
    /// be undone.
    pub fn new(initial: &[(&str, &str)], limits: Limits) -> Result<Self, Error> {
        if limits.history > MAX_HISTORY {
            return Err(Error::HistoryLimitTooLarge);
        }
        if initial.len() > MAX_FIELDS {
            return Err(Error::TooManyFields);
        }
        let mut fields = BTreeMap::new();
        for &(name, value) in initial {
            check_name(name)?;
            check_value(value)?;
            if fields.insert(name.to_owned(), value.to_owned()).is_some() {
                return Err(Error::DuplicateName);
            }
        }
        Ok(Self {
            fields,
            undo: Vec::new(),
            redo: Vec::new(),
            history_limit: limits.history,
            work_left: limits.work,
        })
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.fields.get(name).map(String::as_str)
    }

    /// Number of fields in the current state.
    pub fn len(&self) -> usize {
        self.fields.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }

    pub fn work_left(&self) -> usize {
        self.work_left
    }

    /// Apply every change or none of them.
    ///
    /// Success discards all redo entries. Changes that match the current value
    /// still cost work but are not recorded.
    pub fn apply(&mut self, changes: &[Change<'_>]) -> Result<(), Error> {
        if changes.len() > MAX_CHANGES {
            return Err(Error::TooManyChanges);
        }
        let mut deltas: Vec<Delta> = Vec::new();
        let mut field_count = self.fields.len();
        for (index, change) in changes.iter().enumerate() {
            let (name, after) = match *change {
                Change::Set { name, value } => {
                    check_value(value)?;
                    (name, Some(value))
                }
                Change::Remove { name } => (name, None),
            };
            check_name(name)?;
            if changes[..index].iter().any(|earlier| match *earlier {
                Change::Set { name: other, .. } | Change::Remove { name: other } => other == name,
            }) {
                return Err(Error::DuplicateName);
            }
            let before = self.get(name);
            match (before, after) {
                (None, None) => return Err(Error::UnknownName),
                (None, Some(_)) => field_count += 1,
                (Some(_), None) => field_count -= 1,
                (Some(_), Some(_)) => {}
            }
            if before != after {
                deltas.push(Delta {
                    name: name.to_owned(),
                    before: before.map(str::to_owned),
                    after: after.map(str::to_owned),
                });
            }
        }
        if field_count > MAX_FIELDS {
            return Err(Error::TooManyFields);
        }
        if deltas.is_empty() {
            return Err(Error::NoChange);
        }
        self.charge(cost(changes.iter().map(|change| match *change {
            Change::Set { value, .. } => Some(value),
            Change::Remove { .. } => None,
        })))?;
        // Nothing below can fail with an `Error`.
        for delta in &deltas {
            write(&mut self.fields, &delta.name, delta.after.as_deref());
        }
        self.redo.clear();
        self.undo.push(deltas);
        if self.undo.len() > self.history_limit {
            self.undo.remove(0);
        }
        Ok(())
    }

    /// Restore the fields changed by the newest command.
    pub fn undo(&mut self) -> Result<(), Error> {
        let command = self.undo.last().ok_or(Error::NothingToUndo)?;
        self.charge(cost(command.iter().map(|delta| delta.before.as_deref())))?;
        let command = self.undo.pop().ok_or(Error::NothingToUndo)?;
        for delta in &command {
            write(&mut self.fields, &delta.name, delta.before.as_deref());
        }
        self.redo.push(command);
        Ok(())
    }

    /// Apply the most recently undone command again.
    pub fn redo(&mut self) -> Result<(), Error> {
        let command = self.redo.last().ok_or(Error::NothingToRedo)?;
        self.charge(cost(command.iter().map(|delta| delta.after.as_deref())))?;
        let command = self.redo.pop().ok_or(Error::NothingToRedo)?;
        for delta in &command {
            write(&mut self.fields, &delta.name, delta.after.as_deref());
        }
        self.undo.push(command);
        Ok(())
    }

    fn charge(&mut self, units: usize) -> Result<(), Error> {
        self.work_left = self
            .work_left
            .checked_sub(units)
            .ok_or(Error::WorkExhausted)?;
        Ok(())
    }
}
