//! Synthetic, single-window experiment. Not linked by the ViLok runtime.
use std::io::Cursor;
use vilok::{budget::Budgets, decimal::Decimal, engine};

pub const MAX_CONTROLS: usize = 32;
pub const MAX_TEXT_BYTES: usize = 512;
pub const MAX_BINDING_INPUTS: usize = 8;
/// Explicit stdout marker separating `ask` prompts from the single result
/// payload emitted by a ViLok program bound via `Action::RunVilok`.
pub const RESULT_MARKER: &str = "---VILOK-RESULT---";
// One pass over controls, plus a fixed-size handler. Reset on each event.
const EVENT_STEPS: usize = MAX_CONTROLS + 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id(pub u8);

#[derive(Clone, Copy)]
pub enum Action {
    Greet {
        name: Id,
        output: Id,
    },
    Add {
        a: Id,
        b: Id,
        output: Id,
    },
    Subtract {
        a: Id,
        b: Id,
        output: Id,
    },
    /// Bounded, reusable bridge: executes checked ViLok source under fixed host
    /// budgets, feeding an optional constant mode line plus up to
    /// `MAX_BINDING_INPUTS` typed control values on stdin and writing the final
    /// stdout value into `output`.
    RunVilok {
        source: &'static str,
        mode: Option<&'static str>,
        inputs: &'static [Id],
        output: Id,
    },
}

#[derive(Clone, Copy)]
pub enum Kind {
    TextBox,
    NumberBox,
    TextOutput,
    NumberOutput,
    Button(Action),
}

pub struct Spec {
    pub id: Id,
    pub label: &'static str,
    pub kind: Kind,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    TooManyControls,
    InvalidLabel,
    DuplicateButtonLabel,
    DuplicateId(Id),
    UnknownId(Id),
    WrongKind(Id),
    Disabled(Id),
    InvalidNumber(Id),
    InvalidProgram,
    Arithmetic,
    TextTooLong,
    Budget,
    Closed,
}

// Number edits retain the user's original spelling, even before it parses.
#[derive(Debug, PartialEq, Eq)]
pub enum Value {
    Text(String),
    NumberInput {
        draft: String,
        parsed: Option<Decimal>,
    },
    Number(Decimal),
    Button,
}

struct Control {
    label: &'static str,
    id: Id,
    kind: Kind,
    enabled: bool,
    value: Value,
}

pub enum Event<'a> {
    Edit(Id, &'a str),
    Activate(Id),
    Enable(Id, bool),
    Tab,
    Enter,
    Escape,
    Close,
}

pub struct Window {
    controls: Vec<Control>,
    by_id: [Option<usize>; 256],
    focus: Option<usize>,
    closed: bool,
}

impl Window {
    pub fn new(specs: &[Spec]) -> Result<Self, Error> {
        if specs.len() > MAX_CONTROLS {
            return Err(Error::TooManyControls);
        }
        let mut window = Self {
            controls: Vec::with_capacity(specs.len()),
            by_id: [None; 256],
            focus: None,
            closed: false,
        };
        for (i, s) in specs.iter().enumerate() {
            if s.label.len() > MAX_TEXT_BYTES || s.label.trim().is_empty() {
                return Err(Error::InvalidLabel);
            }
            if window.by_id[usize::from(s.id.0)].replace(i).is_some() {
                return Err(Error::DuplicateId(s.id));
            }
            if matches!(s.kind, Kind::Button(_))
                && specs[..i]
                    .iter()
                    .any(|p| matches!(p.kind, Kind::Button(_)) && p.label == s.label)
            {
                return Err(Error::DuplicateButtonLabel);
            }
            let value = match s.kind {
                Kind::TextBox | Kind::TextOutput => Value::Text(String::new()),
                Kind::NumberBox => Value::NumberInput {
                    draft: "0".into(),
                    parsed: Some(Decimal::ZERO),
                },
                Kind::NumberOutput => Value::Number(Decimal::ZERO),
                Kind::Button(_) => Value::Button,
            };
            window.controls.push(Control {
                label: s.label,
                id: s.id,
                kind: s.kind,
                enabled: true,
                value,
            });
        }
        for c in &window.controls {
            if let Kind::Button(action) = c.kind {
                window.validate_handler(action)?;
            }
        }
        window.focus = window.controls.iter().position(Self::focusable);
        Ok(window)
    }

    fn index(&self, id: Id) -> Result<usize, Error> {
        self.by_id[usize::from(id.0)].ok_or(Error::UnknownId(id))
    }

    fn validate_handler(&self, action: Action) -> Result<(), Error> {
        let check = |id, matches: fn(Kind) -> bool| {
            let kind = self.controls[self.index(id)?].kind;
            if matches(kind) {
                Ok(())
            } else {
                Err(Error::WrongKind(id))
            }
        };
        match action {
            Action::Greet { name, output } => {
                check(name, |k| matches!(k, Kind::TextBox))?;
                check(output, |k| matches!(k, Kind::TextOutput))
            }
            Action::Add { a, b, output } | Action::Subtract { a, b, output } => {
                check(a, |k| matches!(k, Kind::NumberBox))?;
                check(b, |k| matches!(k, Kind::NumberBox))?;
                check(output, |k| matches!(k, Kind::NumberOutput))
            }
            Action::RunVilok {
                source,
                inputs,
                output,
                ..
            } => {
                if inputs.len() > MAX_BINDING_INPUTS {
                    return Err(Error::InvalidProgram);
                }
                for &id in inputs {
                    check(id, |k| matches!(k, Kind::NumberBox | Kind::TextBox))?;
                }
                check(output, |k| {
                    matches!(k, Kind::NumberOutput | Kind::TextOutput)
                })?;
                engine::check_with_budgets(source, &Budgets::default())
                    .map_err(|_| Error::InvalidProgram)?;
                Ok(())
            }
        }
    }

    pub fn value(&self, id: Id) -> Result<&Value, Error> {
        Ok(&self.controls[self.index(id)?].value)
    }
    pub fn label(&self, id: Id) -> Result<&str, Error> {
        Ok(self.controls[self.index(id)?].label)
    }
    pub fn focus(&self) -> Option<Id> {
        self.focus.map(|i| self.controls[i].id)
    }
    fn focusable(c: &Control) -> bool {
        c.enabled && matches!(c.kind, Kind::TextBox | Kind::NumberBox | Kind::Button(_))
    }

    // The slice is visited at most once, in declaration order, wrapping once.
    fn next_focus(&self, after: Option<usize>, steps: &mut usize) -> Result<Option<usize>, Error> {
        let n = self.controls.len();
        for offset in 0..n {
            charge(steps, 1)?;
            let i = (after.map_or(0, |i| i + 1) + offset) % n;
            if Self::focusable(&self.controls[i]) {
                return Ok(Some(i));
            }
        }
        Ok(None)
    }

    pub fn dispatch(&mut self, event: Event<'_>) -> Result<(), Error> {
        self.dispatch_with_limit(event, EVENT_STEPS)
    }

    fn dispatch_with_limit(&mut self, event: Event<'_>, mut steps: usize) -> Result<(), Error> {
        if self.closed {
            return Err(Error::Closed);
        }
        charge(&mut steps, 1)?;
        match event {
            Event::Close => {
                self.closed = true;
                self.focus = None;
            }
            Event::Escape => {}
            Event::Tab => self.focus = self.next_focus(self.focus, &mut steps)?,
            Event::Enter => {
                if let Some(i) = self.focus
                    && matches!(self.controls[i].kind, Kind::Button(_))
                {
                    self.activate(i, &mut steps)?;
                }
            }
            Event::Activate(id) => {
                let i = self.index(id)?;
                self.activate(i, &mut steps)?;
            }
            Event::Edit(id, raw) => {
                let i = self.index(id)?;
                let c = &mut self.controls[i];
                if !c.enabled {
                    return Err(Error::Disabled(id));
                }
                if raw.len() > MAX_TEXT_BYTES {
                    return Err(Error::TextTooLong);
                }
                c.value = match c.kind {
                    Kind::TextBox => Value::Text(raw.to_owned()),
                    Kind::NumberBox => Value::NumberInput {
                        draft: raw.to_owned(),
                        parsed: Decimal::parse(raw).ok(),
                    },
                    _ => return Err(Error::WrongKind(id)),
                };
            }
            Event::Enable(id, enabled) => {
                let i = self.index(id)?;
                let c = &self.controls[i];
                if !matches!(c.kind, Kind::TextBox | Kind::NumberBox | Kind::Button(_)) {
                    return Err(Error::WrongKind(id));
                }
                if self.focus == Some(i) && !enabled {
                    // Skip i without mutating enabled until budget checks finish.
                    self.focus = self
                        .next_focus(Some(i), &mut steps)?
                        .filter(|next| *next != i);
                } else if self.focus.is_none() && enabled {
                    self.focus = Some(i);
                }
                self.controls[i].enabled = enabled;
            }
        }
        Ok(())
    }

    fn activate(&mut self, i: usize, steps: &mut usize) -> Result<(), Error> {
        let c = &self.controls[i];
        if !c.enabled {
            return Err(Error::Disabled(c.id));
        }
        let Kind::Button(action) = c.kind else {
            return Err(Error::WrongKind(c.id));
        };
        // A press is one transaction. Report the first invalid active box, not
        // its contents, and do not alter the last successfully computed result.
        for c in &self.controls {
            charge(steps, 1)?;
            if c.enabled && matches!(c.value, Value::NumberInput { parsed: None, .. }) {
                return Err(Error::InvalidNumber(c.id));
            }
        }
        let number = |id| match self.value(id)? {
            Value::NumberInput { parsed, .. } => parsed.ok_or(Error::InvalidNumber(id)),
            _ => Err(Error::WrongKind(id)),
        };
        charge(steps, 4)?;
        let (output, value) = match action {
            Action::Greet { name, output } => {
                let Value::Text(name) = self.value(name)? else {
                    return Err(Error::WrongKind(name));
                };
                if name.len() > MAX_TEXT_BYTES - "Hello, ".len() {
                    return Err(Error::TextTooLong);
                }
                (output, Value::Text(format!("Hello, {name}")))
            }
            Action::Add { a, b, output } | Action::Subtract { a, b, output } => {
                let (x, y) = (number(a)?, number(b)?);
                let result = if matches!(action, Action::Add { .. }) {
                    x.checked_add(y)
                } else {
                    x.checked_sub(y)
                };
                (
                    output,
                    Value::Number(result.map_err(|_| Error::Arithmetic)?),
                )
            }
            Action::RunVilok {
                source,
                mode,
                inputs,
                output,
            } => {
                let budgets = Budgets::default();
                let program = engine::check_with_budgets(source, &budgets)
                    .map_err(|_| Error::InvalidProgram)?;
                let mut stdin = String::new();
                if let Some(m) = mode {
                    stdin.push_str(m);
                    stdin.push('\n');
                }
                for &id in inputs {
                    match self.value(id)? {
                        Value::NumberInput { parsed, .. } => {
                            let x = parsed.ok_or(Error::InvalidNumber(id))?;
                            stdin.push_str(&x.to_string());
                            stdin.push('\n');
                        }
                        Value::Text(s) => {
                            if s.contains(['\n', '\r']) {
                                return Err(Error::TextTooLong);
                            }
                            stdin.push_str(s);
                            stdin.push('\n');
                        }
                        _ => return Err(Error::WrongKind(id)),
                    }
                }
                let mut reader = Cursor::new(stdin.into_bytes());
                let mut stdout = Vec::new();
                program
                    .run_with_budgets(&mut reader, &mut stdout, &budgets)
                    .map_err(|_| Error::Arithmetic)?;
                let text = String::from_utf8(stdout).map_err(|_| Error::Arithmetic)?;
                let payload = extract_vilok_result(&text)?;
                let out_kind = self.controls[self.index(output)?].kind;
                let value = match out_kind {
                    Kind::NumberOutput => {
                        let result = Decimal::parse(payload).map_err(|_| Error::Arithmetic)?;
                        Value::Number(result)
                    }
                    Kind::TextOutput => {
                        if payload.len() > MAX_TEXT_BYTES {
                            return Err(Error::TextTooLong);
                        }
                        Value::Text(payload.to_owned())
                    }
                    _ => return Err(Error::WrongKind(output)),
                };
                (output, value)
            }
        };
        let i = self.index(output)?;
        self.controls[i].value = value;
        Ok(())
    }
}

fn charge(steps: &mut usize, cost: usize) -> Result<(), Error> {
    *steps = steps.checked_sub(cost).ok_or(Error::Budget)?;
    Ok(())
}

/// Extracts the exact result payload emitted after [`RESULT_MARKER`], stripping
/// only the single trailing newline written by `show` (preserving colons,
/// leading/trailing whitespace, empty strings, and even literal occurrences of
/// `RESULT_MARKER` inside user text verbatim).
///
/// Contract: a bound ViLok program must not `show` anything before
/// `RESULT_MARKER`; `ask` prompts alone only emit `[a-z_]+: ` identifier names
/// and cannot contain the marker. A program that echoes user text prior to the
/// marker could have its in-band boundary spoofed by that input (a dedicated
/// out-of-band engine result channel would remove this contract).
fn extract_vilok_result(stdout: &str) -> Result<&str, Error> {
    let mut offset = 0;
    while let Some(rel) = stdout[offset..].find(RESULT_MARKER) {
        let after = offset + rel + RESULT_MARKER.len();
        let rest = if let Some(r) = stdout[after..].strip_prefix("\r\n") {
            r
        } else if let Some(r) = stdout[after..].strip_prefix('\n') {
            r
        } else {
            offset = after;
            continue;
        };
        return rest
            .strip_suffix("\r\n")
            .or_else(|| rest.strip_suffix('\n'))
            .ok_or(Error::Arithmetic);
    }
    Err(Error::Arithmetic)
}

#[cfg(test)]
mod budget_tests {
    use super::*;
    #[test]
    fn exhausted_handler_budget_preserves_output_and_next_event_gets_fresh_budget() {
        let mut w = Window::new(&[
            Spec {
                id: Id(1),
                label: "Name",
                kind: Kind::TextBox,
            },
            Spec {
                id: Id(2),
                label: "Greeting",
                kind: Kind::TextOutput,
            },
            Spec {
                id: Id(3),
                label: "Say hello",
                kind: Kind::Button(Action::Greet {
                    name: Id(1),
                    output: Id(2),
                }),
            },
        ])
        .unwrap();
        assert_eq!(
            w.dispatch_with_limit(Event::Activate(Id(3)), 4),
            Err(Error::Budget)
        );
        assert_eq!(w.value(Id(2)), Ok(&Value::Text(String::new())));
        w.dispatch(Event::Activate(Id(3))).unwrap();
        assert_eq!(w.value(Id(2)), Ok(&Value::Text("Hello, ".into())));
    }
}
