//! Proposal-only, backend-neutral form validation state model.
//!
//! This isolated prototype is not linked by the ViLok runtime and adds no
//! window syntax, layout behaviour, native GUI dependency, or host permission.
//! A backend can render the drafts, field errors, committed values, and focus
//! target exposed here however it chooses.
//!
//! Submit is transactional: every field is validated into a candidate state
//! first, and the previously committed state is replaced only when all fields
//! are valid. A rejected submit keeps every draft, records a text error on
//! each invalid field, and moves keyboard focus to the first invalid field in
//! declaration order. Editing a field clears that field's now-stale error;
//! other field errors remain until the next submit revalidates the whole form.

use vilok::decimal::Decimal;

/// Maximum number of fields in one form.
pub const MAX_FIELDS: usize = 16;
/// Maximum UTF-8 bytes accepted for one label or one text draft.
pub const MAX_TEXT_BYTES: usize = 512;
/// Maximum total event work units one form instance will perform.
///
/// Each event costs one unit, a submit costs one extra unit per field, and
/// tabbing costs one extra unit per field scanned. Once the budget is spent,
/// further events are rejected without changing form state, so a backend
/// cannot drive unbounded validation or focus work through this model.
pub const MAX_WORK_UNITS: usize = 4_096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Id(pub u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text {
        required: bool,
    },
    Number {
        required: bool,
        minimum: Option<Decimal>,
        maximum: Option<Decimal>,
    },
    /// A required boolean must be `true` to submit, for example consent.
    Boolean {
        required: bool,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct FieldSpec {
    pub id: Id,
    pub label: &'static str,
    pub kind: FieldKind,
    /// Initial draft text. Boolean fields use exactly `true` or `false`, and
    /// number fields use the same decimal spelling accepted on submit.
    /// The initial value must itself be valid; it becomes the first
    /// committed state.
    pub initial: &'static str,
}

/// A validated, committed field value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// An optional field left blank.
    Empty,
    Text(String),
    Number(Decimal),
    Boolean(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    EmptyForm,
    TooManyFields,
    DuplicateId(Id),
    InvalidLabel(Id),
    InvalidRange(Id),
    InvalidInitial(Id),
    UnknownId(Id),
    WrongKind(Id),
    TextTooLong(Id),
    WorkBudgetExceeded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitOutcome {
    /// All fields validated and the committed state was replaced atomically.
    Committed,
    /// Nothing was committed. Focus now points at `first_invalid`.
    Rejected {
        first_invalid: Id,
        error_count: usize,
    },
}

pub enum Event<'a> {
    Edit(Id, &'a str),
    SetBoolean(Id, bool),
    /// Move keyboard focus to the next field, wrapping in declaration order.
    Tab,
    /// Move keyboard focus to the previous field, wrapping in reverse order.
    ShiftTab,
    Submit,
}

struct Field {
    id: Id,
    label: &'static str,
    kind: FieldKind,
    draft: String,
    error: Option<String>,
    committed: Value,
}

pub struct Form {
    fields: Vec<Field>,
    focus: usize,
    work_units: usize,
}

impl Form {
    pub fn new(specs: &[FieldSpec]) -> Result<Self, Error> {
        if specs.is_empty() {
            return Err(Error::EmptyForm);
        }
        if specs.len() > MAX_FIELDS {
            return Err(Error::TooManyFields);
        }
        let mut fields = Vec::with_capacity(specs.len());
        for spec in specs {
            if fields.iter().any(|field: &Field| field.id == spec.id) {
                return Err(Error::DuplicateId(spec.id));
            }
            if spec.label.trim().is_empty() || spec.label.len() > MAX_TEXT_BYTES {
                return Err(Error::InvalidLabel(spec.id));
            }
            if let FieldKind::Number {
                minimum: Some(minimum),
                maximum: Some(maximum),
                ..
            } = spec.kind
                && minimum > maximum
            {
                return Err(Error::InvalidRange(spec.id));
            }
            if spec.initial.len() > MAX_TEXT_BYTES {
                return Err(Error::TextTooLong(spec.id));
            }
            let committed = validate(spec.kind, spec.initial)
                .map_err(|_| Error::InvalidInitial(spec.id))?;
            fields.push(Field {
                id: spec.id,
                label: spec.label,
                kind: spec.kind,
                draft: spec.initial.to_owned(),
                error: None,
                committed,
            });
        }
        Ok(Self {
            fields,
            focus: 0,
            work_units: 0,
        })
    }

    fn index(&self, id: Id) -> Result<usize, Error> {
        self.fields
            .iter()
            .position(|field| field.id == id)
            .ok_or(Error::UnknownId(id))
    }

    fn charge(&mut self, units: usize) -> Result<(), Error> {
        let total = self
            .work_units
            .checked_add(units)
            .ok_or(Error::WorkBudgetExceeded)?;
        if total > MAX_WORK_UNITS {
            return Err(Error::WorkBudgetExceeded);
        }
        self.work_units = total;
        Ok(())
    }

    /// The field a backend should give keyboard focus to.
    pub fn focus(&self) -> Id {
        self.fields[self.focus].id
    }

    pub fn draft(&self, id: Id) -> Result<&str, Error> {
        Ok(&self.fields[self.index(id)?].draft)
    }

    /// The current field-specific error text, if the last submit rejected
    /// this field and it has not been edited since.
    pub fn error(&self, id: Id) -> Result<Option<&str>, Error> {
        Ok(self.fields[self.index(id)?].error.as_deref())
    }

    /// All current field errors, in declaration order.
    pub fn errors(&self) -> Vec<(Id, &str)> {
        self.fields
            .iter()
            .filter_map(|field| field.error.as_deref().map(|error| (field.id, error)))
            .collect()
    }

    /// The last successfully committed value for a field. Rejected submits
    /// never change this.
    pub fn committed(&self, id: Id) -> Result<&Value, Error> {
        Ok(&self.fields[self.index(id)?].committed)
    }

    pub fn dispatch(&mut self, event: Event<'_>) -> Result<Option<SubmitOutcome>, Error> {
        match event {
            Event::Edit(id, raw) => {
                let index = self.index(id)?;
                if matches!(self.fields[index].kind, FieldKind::Boolean { .. }) {
                    return Err(Error::WrongKind(id));
                }
                if raw.len() > MAX_TEXT_BYTES {
                    return Err(Error::TextTooLong(id));
                }
                self.charge(1)?;
                let field = &mut self.fields[index];
                field.draft.clear();
                field.draft.push_str(raw);
                // The old error described the old draft, so it is stale now.
                field.error = None;
                Ok(None)
            }
            Event::SetBoolean(id, value) => {
                let index = self.index(id)?;
                if !matches!(self.fields[index].kind, FieldKind::Boolean { .. }) {
                    return Err(Error::WrongKind(id));
                }
                self.charge(1)?;
                let field = &mut self.fields[index];
                field.draft.clear();
                field.draft.push_str(if value { "true" } else { "false" });
                field.error = None;
                Ok(None)
            }
            Event::Tab => {
                self.charge(1 + self.fields.len())?;
                self.focus = (self.focus + 1) % self.fields.len();
                Ok(None)
            }
            Event::ShiftTab => {
                self.charge(1 + self.fields.len())?;
                self.focus = (self.focus + self.fields.len() - 1) % self.fields.len();
                Ok(None)
            }
            Event::Submit => Ok(Some(self.submit()?)),
        }
    }

    fn submit(&mut self) -> Result<SubmitOutcome, Error> {
        self.charge(1 + self.fields.len())?;

        // Validate everything into a candidate first. Committed values are
        // touched only after every field is known to be valid, which is
        // what makes the submit atomic.
        let mut candidate = Vec::with_capacity(self.fields.len());
        let mut errors: Vec<Option<String>> = Vec::with_capacity(self.fields.len());
        let mut first_invalid = None;
        let mut error_count = 0;
        for (index, field) in self.fields.iter().enumerate() {
            match validate(field.kind, &field.draft) {
                Ok(value) => {
                    candidate.push(value);
                    errors.push(None);
                }
                Err(reason) => {
                    candidate.push(Value::Empty);
                    errors.push(Some(format!("{} {}", field.label, reason)));
                    if first_invalid.is_none() {
                        first_invalid = Some(index);
                    }
                    error_count += 1;
                }
            }
        }

        for (field, error) in self.fields.iter_mut().zip(errors) {
            field.error = error;
        }

        match first_invalid {
            None => {
                for (field, value) in self.fields.iter_mut().zip(candidate) {
                    field.committed = value;
                }
                Ok(SubmitOutcome::Committed)
            }
            Some(index) => {
                self.focus = index;
                Ok(SubmitOutcome::Rejected {
                    first_invalid: self.fields[index].id,
                    error_count,
                })
            }
        }
    }
}

/// Validate one draft, returning the typed value or a plain-English reason
/// that follows the field label, for example `Age must be a number.`
fn validate(kind: FieldKind, draft: &str) -> Result<Value, &'static str> {
    match kind {
        FieldKind::Text { required } => {
            let trimmed = draft.trim();
            if trimmed.is_empty() {
                if required {
                    Err("is required.")
                } else {
                    Ok(Value::Empty)
                }
            } else {
                Ok(Value::Text(trimmed.to_owned()))
            }
        }
        FieldKind::Number {
            required,
            minimum,
            maximum,
        } => {
            let trimmed = draft.trim();
            if trimmed.is_empty() {
                return if required {
                    Err("is required.")
                } else {
                    Ok(Value::Empty)
                };
            }
            let value = Decimal::parse(trimmed).map_err(|_| "must be a number.")?;
            if minimum.is_some_and(|minimum| value < minimum) {
                return Err("is below the allowed minimum.");
            }
            if maximum.is_some_and(|maximum| value > maximum) {
                return Err("is above the allowed maximum.");
            }
            Ok(Value::Number(value))
        }
        FieldKind::Boolean { required } => match draft {
            "true" => Ok(Value::Boolean(true)),
            "false" if required => Err("must be accepted."),
            "false" => Ok(Value::Boolean(false)),
            _ => Err("must be true or false."),
        },
    }
}
