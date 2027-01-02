//! Proposal-only, backend-neutral navigation model for a multi-step form.
//!
//! This isolated prototype is not linked by the ViLok runtime. It opens no
//! window, reads and writes no files, uses no network and adds no syntax.
//!
//! Each step is one [`Form`] from `form_validation_prototype`, so fields,
//! drafts, errors, focus and validation are reused, not written again here.
//! This module only owns what sits above a form: the declared steps, the routes
//! between them, the path taken so far and the limits on all three. Turning
//! keys into events is left to the host and is not part of this model.
//!
//! Every refused call (`Err`) leaves the wizard exactly as it was. Limits, the
//! cost of each event and remaining gaps are in `docs/design/wizard-navigation.md`.

use crate::form_validation_prototype::{
    Error as FormError, Event as FormEvent, FieldKind, FieldSpec, Form, Id, MAX_TEXT_BYTES,
    SubmitOutcome, Value,
};
use vilok::decimal::Decimal;

/// Maximum number of declared steps. Step sets are kept as bits of a `u16`.
pub const MAX_STEPS: usize = 16;
/// Maximum number of routes out of one step.
pub const MAX_ROUTES: usize = 8;
/// Largest `Limits::history` a host may ask for.
pub const MAX_HISTORY: usize = 32;
/// Largest `Limits::moves` a host may ask for.
pub const MAX_MOVES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StepId(pub u8);

/// A check on the accepted values of the step being left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum When {
    Always,
    BooleanIs(Id, bool),
    /// Compared with the accepted text, which has no spaces around it.
    TextIs(Id, String),
    /// False when an optional number was left blank.
    NumberAtLeast(Id, Decimal),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Step(StepId),
    Finish,
}

#[derive(Clone, Debug)]
pub struct Route {
    pub when: When,
    pub to: Target,
}

#[derive(Clone, Debug)]
pub struct StepSpec {
    pub id: StepId,
    pub title: String,
    pub fields: Vec<FieldSpec>,
    /// Fields that open unanswered: blank, or `false` for a boolean. A form
    /// needs valid starting values, so this is how a required field starts
    /// empty and has to be filled in.
    pub unanswered: Vec<Id>,
    /// Checked in order; the first match wins. The last one must be the only
    /// `When::Always`, so an accepted step always has somewhere to go.
    pub routes: Vec<Route>,
}

/// What a step shows when it is entered forward again.
///
/// Going back is the same under both: the earlier step shows the answers that
/// were accepted there, ready to edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EarlierInput {
    /// Show whatever was last typed in that step, valid or not.
    Keep,
    /// Show the declared starting values.
    StartFresh,
}

/// Whether the declared steps may loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cycles {
    /// Refuse a wizard whose routes can lead back to an earlier step.
    Refuse,
    /// Allow loops, with each step at most this many times on the current path.
    AtMost(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// How many earlier steps can be waiting behind the current one.
    pub history: usize,
    /// How many `Next` and `Back` events are handled before the wizard can
    /// only be cancelled. A `Next` rejected by validation counts.
    pub moves: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    pub earlier_input: EarlierInput,
    pub cycles: Cycles,
    pub limits: Limits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    // Refused when the wizard is declared.
    InvalidLimits,
    NoSteps,
    TooManySteps,
    DuplicateStep(StepId),
    InvalidTitle(StepId),
    DuplicateUnanswered(StepId, Id),
    TooManyRoutes(StepId),
    /// The last route, and no other, must be `When::Always`.
    InvalidFallback(StepId),
    UnknownTarget(StepId, StepId),
    /// The field is missing, of another kind, or can never meet the condition.
    InvalidCondition(StepId, Id),
    /// No route leads to this step.
    Unreachable(StepId),
    /// No route from this step ever reaches the finish.
    CannotFinish(StepId),
    /// This step can lead back to itself and the policy refuses that.
    Cycle(StepId),

    // Refused while the wizard is running.
    Closed,
    /// The event was meant for another step, for example a second click on a
    /// Next button that has already worked.
    NotCurrentStep(StepId),
    AtFirstStep,
    MovesUsedUp,
    HistoryFull,
    VisitLimit(StepId),

    /// A form refused its fields or an edit.
    Form(StepId, FormError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event<'a> {
    Edit(Id, &'a str),
    SetBoolean(Id, bool),
    Next,
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Edited,
    /// The wizard is now on this step.
    Moved(StepId),
    /// The step is not valid, so the wizard stayed where it was. The form
    /// holds the error text and focus is on `first_invalid`.
    Rejected {
        first_invalid: Id,
        error_count: usize,
    },
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Editing(StepId),
    Finished,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer<'a> {
    pub step: StepId,
    pub field: Id,
    pub value: &'a Value,
}

/// One step on the current path. Each visit owns its form, so repeating a step
/// cannot change answers that an earlier visit's route was chosen from.
struct Visit {
    step: usize,
    form: Form,
}

enum State {
    Editing,
    Finished,
    Cancelled,
}

pub struct Wizard {
    steps: Vec<StepSpec>,
    policy: Policy,
    state: State,
    /// The path, oldest first. Never empty unless cancelled.
    path: Vec<Visit>,
    /// Last drafts of each step, used only by `EarlierInput::Keep`.
    remembered: Vec<Option<Vec<String>>>,
    moves: usize,
}

impl Wizard {
    /// Check the whole declaration and open the first step.
    pub fn new(steps: Vec<StepSpec>, policy: Policy) -> Result<Self, Error> {
        let Limits { history, moves } = policy.limits;
        if history > MAX_HISTORY
            || !(1..=MAX_MOVES).contains(&moves)
            // One visit would make a declared loop impossible to follow.
            || matches!(policy.cycles, Cycles::AtMost(visits) if !(2..=MAX_HISTORY + 1).contains(&visits))
        {
            return Err(Error::InvalidLimits);
        }
        if steps.is_empty() {
            return Err(Error::NoSteps);
        }
        if steps.len() > MAX_STEPS {
            return Err(Error::TooManySteps);
        }
        for (index, step) in steps.iter().enumerate() {
            if steps[..index].iter().any(|earlier| earlier.id == step.id) {
                return Err(Error::DuplicateStep(step.id));
            }
            check_step(step)?;
        }
        check_graph(&steps, policy.cycles)?;

        let first = Visit {
            step: 0,
            form: open_form(&steps[0], None)?,
        };
        Ok(Self {
            remembered: vec![None; steps.len()],
            steps,
            policy,
            state: State::Editing,
            path: vec![first],
            moves: 0,
        })
    }

    pub fn status(&self) -> Status {
        match (&self.state, self.path.last()) {
            (State::Editing, Some(visit)) => Status::Editing(self.steps[visit.step].id),
            (State::Finished, _) => Status::Finished,
            _ => Status::Cancelled,
        }
    }

    /// Title and read-only form of the current step. `None` once closed.
    pub fn current(&self) -> Option<(&str, &Form)> {
        let visit = self.current_visit().ok()?;
        Some((&self.steps[visit.step].title, &visit.form))
    }

    /// Steps behind the current one, oldest first. Empty once closed.
    pub fn history(&self) -> Vec<StepId> {
        if self.current_visit().is_err() {
            return Vec::new();
        }
        self.path[..self.path.len() - 1]
            .iter()
            .map(|visit| self.steps[visit.step].id)
            .collect()
    }

    pub fn moves_left(&self) -> usize {
        self.policy.limits.moves - self.moves
    }

    /// The accepted answers in the order the steps were visited. `None` until
    /// the wizard finishes, so a host cannot act on half an answer. Steps that
    /// were left by going back are not included.
    pub fn answers(&self) -> Option<Vec<Answer<'_>>> {
        if !matches!(self.state, State::Finished) {
            return None;
        }
        let mut answers = Vec::new();
        for visit in &self.path {
            let step = &self.steps[visit.step];
            for field in &step.fields {
                answers.push(Answer {
                    step: step.id,
                    field: field.id,
                    value: visit.form.committed(field.id).ok()?,
                });
            }
        }
        Some(answers)
    }

    /// Close without a result and drop everything that was typed. This never
    /// depends on a limit, so there is always a way out.
    pub fn cancel(&mut self) -> Result<(), Error> {
        self.current_visit()?;
        self.state = State::Cancelled;
        self.path.clear();
        self.remembered.clear();
        Ok(())
    }

    /// Handle one event that the user made while looking at step `on`.
    pub fn dispatch(&mut self, on: StepId, event: Event<'_>) -> Result<Outcome, Error> {
        if self.steps[self.current_visit()?.step].id != on {
            return Err(Error::NotCurrentStep(on));
        }
        match event {
            Event::Edit(id, text) => self.edit(on, FormEvent::Edit(id, text)),
            Event::SetBoolean(id, value) => self.edit(on, FormEvent::SetBoolean(id, value)),
            Event::Next => self.next(on),
            Event::Back => self.back(),
        }
    }

    fn current_visit(&self) -> Result<&Visit, Error> {
        match self.state {
            State::Editing => self.path.last().ok_or(Error::Closed),
            _ => Err(Error::Closed),
        }
    }

    fn send_to_form(
        &mut self,
        on: StepId,
        event: FormEvent<'_>,
    ) -> Result<Option<SubmitOutcome>, Error> {
        let visit = self.path.last_mut().ok_or(Error::Closed)?;
        visit
            .form
            .dispatch(event)
            .map_err(|error| Error::Form(on, error))
    }

    fn edit(&mut self, on: StepId, event: FormEvent<'_>) -> Result<Outcome, Error> {
        self.send_to_form(on, event)?;
        Ok(Outcome::Edited)
    }

    fn check_moves(&self) -> Result<(), Error> {
        if self.moves >= self.policy.limits.moves {
            return Err(Error::MovesUsedUp);
        }
        Ok(())
    }

    fn next(&mut self, on: StepId) -> Result<Outcome, Error> {
        self.check_moves()?;
        let visit = self.current_visit()?;
        let here = visit.step;
        let typed = drafts(&self.steps[here], &visit.form)?;

        // A submit changes the form, and only its accepted values say where to
        // go. Try it on a copy, so that a move refused by a limit below leaves
        // the real form untouched.
        let mut trial = open_form(&self.steps[here], Some(&typed))?;
        let accepted = matches!(
            trial
                .dispatch(FormEvent::Submit)
                .map_err(|error| Error::Form(on, error))?,
            Some(SubmitOutcome::Committed)
        );
        let target = if accepted {
            Some(choose_route(&self.steps[here], &trial)?)
        } else {
            None
        };
        let next_visit = match target {
            Some(Target::Step(to)) => Some(self.prepare_visit(on, to, here, &typed)?),
            _ => None,
        };

        // The last thing that can fail. It changes nothing when it does.
        let outcome = self.send_to_form(on, FormEvent::Submit)?;
        self.moves += 1;
        if let Some(SubmitOutcome::Rejected {
            first_invalid,
            error_count,
        }) = outcome
        {
            return Ok(Outcome::Rejected {
                first_invalid,
                error_count,
            });
        }
        let Some(visit) = next_visit else {
            self.state = State::Finished;
            self.remembered.clear();
            return Ok(Outcome::Finished);
        };
        self.remember(here, typed);
        let entered = self.steps[visit.step].id;
        self.path.push(visit);
        Ok(Outcome::Moved(entered))
    }

    /// Check the limits for entering `to` and build its form, changing nothing.
    fn prepare_visit(
        &self,
        from: StepId,
        to: StepId,
        here: usize,
        typed: &[String],
    ) -> Result<Visit, Error> {
        let step = position(&self.steps, to).ok_or(Error::UnknownTarget(from, to))?;
        // Moving on puts the current step into history as well.
        if self.path.len() > self.policy.limits.history {
            return Err(Error::HistoryFull);
        }
        if let Cycles::AtMost(visits) = self.policy.cycles
            && self.path.iter().filter(|visit| visit.step == step).count() >= visits
        {
            return Err(Error::VisitLimit(to));
        }
        let earlier = match self.policy.earlier_input {
            EarlierInput::StartFresh => None,
            EarlierInput::Keep if step == here => Some(typed),
            EarlierInput::Keep => self.remembered[step].as_deref(),
        };
        Ok(Visit {
            step,
            form: open_form(&self.steps[step], earlier)?,
        })
    }

    fn back(&mut self) -> Result<Outcome, Error> {
        let [.., earlier, current] = self.path.as_slice() else {
            return Err(Error::AtFirstStep);
        };
        self.check_moves()?;
        let (here, to) = (current.step, self.steps[earlier.step].id);
        let typed = drafts(&self.steps[here], &current.form)?;
        self.remember(here, typed);
        self.path.pop();
        self.moves += 1;
        Ok(Outcome::Moved(to))
    }

    fn remember(&mut self, step: usize, typed: Vec<String>) {
        if self.policy.earlier_input == EarlierInput::Keep {
            self.remembered[step] = Some(typed);
        }
    }
}

fn position(steps: &[StepSpec], id: StepId) -> Option<usize> {
    steps.iter().position(|step| step.id == id)
}

/// Build a step's form showing `typed`, or its starting values without it.
fn open_form(step: &StepSpec, typed: Option<&[String]>) -> Result<Form, Error> {
    let fail = |error| Error::Form(step.id, error);
    let mut form = Form::new(&step.fields).map_err(fail)?;
    for (index, field) in step.fields.iter().enumerate() {
        let boolean = matches!(field.kind, FieldKind::Boolean { .. });
        let text = match typed {
            Some(typed) => typed[index].as_str(),
            None if !step.unanswered.contains(&field.id) => continue,
            None if boolean => "false",
            None => "",
        };
        let event = if boolean {
            FormEvent::SetBoolean(field.id, text == "true")
        } else {
            FormEvent::Edit(field.id, text)
        };
        form.dispatch(event).map_err(fail)?;
    }
    Ok(form)
}

fn drafts(step: &StepSpec, form: &Form) -> Result<Vec<String>, Error> {
    step.fields
        .iter()
        .map(|field| form.draft(field.id).map(str::to_owned))
        .collect::<Result<_, _>>()
        .map_err(|error| Error::Form(step.id, error))
}

fn choose_route(step: &StepSpec, form: &Form) -> Result<Target, Error> {
    for route in &step.routes {
        let value = |id| {
            form.committed(id)
                .map_err(|error| Error::Form(step.id, error))
        };
        let matched = match &route.when {
            When::Always => true,
            When::BooleanIs(id, wanted) => *value(*id)? == Value::Boolean(*wanted),
            When::TextIs(id, wanted) => matches!(value(*id)?, Value::Text(text) if text == wanted),
            When::NumberAtLeast(id, least) => {
                matches!(value(*id)?, Value::Number(number) if number >= least)
            }
        };
        if matched {
            return Ok(route.to);
        }
    }
    // `check_step` requires a final `When::Always`.
    Err(Error::InvalidFallback(step.id))
}

fn check_step(step: &StepSpec) -> Result<(), Error> {
    if step.title.trim().is_empty() || step.title.len() > MAX_TEXT_BYTES {
        return Err(Error::InvalidTitle(step.id));
    }
    // Checks the fields and their starting values, using the form's own rules.
    let form = Form::new(&step.fields).map_err(|error| Error::Form(step.id, error))?;
    for (index, id) in step.unanswered.iter().enumerate() {
        // Unknown first: with known, distinct IDs the list cannot outgrow the
        // form's own field limit.
        form.draft(*id)
            .map_err(|error| Error::Form(step.id, error))?;
        if step.unanswered[..index].contains(id) {
            return Err(Error::DuplicateUnanswered(step.id, *id));
        }
    }
    if step.routes.len() > MAX_ROUTES {
        return Err(Error::TooManyRoutes(step.id));
    }
    let fallback = step
        .routes
        .iter()
        .position(|route| route.when == When::Always);
    if fallback.is_none() || fallback != step.routes.len().checked_sub(1) {
        return Err(Error::InvalidFallback(step.id));
    }
    for route in &step.routes {
        let kind = |id| {
            step.fields
                .iter()
                .find(|field| field.id == id)
                .map(|field| field.kind)
        };
        let (id, valid) = match &route.when {
            When::Always => continue,
            // A required boolean is only ever accepted as `true`.
            When::BooleanIs(id, wanted) => (
                *id,
                matches!(kind(*id), Some(FieldKind::Boolean { required }) if *wanted || !required),
            ),
            When::TextIs(id, wanted) => (
                *id,
                // Accepted text is trimmed and not blank, so anything else
                // could never match.
                matches!(kind(*id), Some(FieldKind::Text { .. }))
                    && !wanted.is_empty()
                    && wanted.len() <= MAX_TEXT_BYTES
                    && wanted.trim() == wanted,
            ),
            When::NumberAtLeast(id, least) => (
                *id,
                matches!(
                    kind(*id),
                    Some(FieldKind::Number { maximum, .. })
                        if maximum.is_none_or(|maximum| *least <= maximum)
                ),
            ),
        };
        if !valid {
            return Err(Error::InvalidCondition(step.id, id));
        }
    }
    Ok(())
}

/// Check the routes as a graph. Every route is treated as possible; whether its
/// condition can really be met is not analysed.
fn check_graph(steps: &[StepSpec], cycles: Cycles) -> Result<(), Error> {
    let mut leads_to = [0u16; MAX_STEPS];
    let mut finishes = 0u16;
    for (index, step) in steps.iter().enumerate() {
        for route in &step.routes {
            match route.to {
                Target::Finish => finishes |= 1 << index,
                Target::Step(to) => {
                    let to = position(steps, to).ok_or(Error::UnknownTarget(step.id, to))?;
                    leads_to[index] |= 1 << to;
                }
            }
        }
    }
    let from_start = reachable(&leads_to, 1);
    for (index, step) in steps.iter().enumerate() {
        let bit = 1 << index;
        let after = reachable(&leads_to, leads_to[index]);
        if from_start & bit == 0 {
            return Err(Error::Unreachable(step.id));
        }
        if (after | bit) & finishes == 0 {
            return Err(Error::CannotFinish(step.id));
        }
        if cycles == Cycles::Refuse && after & bit != 0 {
            return Err(Error::Cycle(step.id));
        }
    }
    Ok(())
}

/// Every step in `from`, plus every step reachable from one of them.
fn reachable(leads_to: &[u16; MAX_STEPS], from: u16) -> u16 {
    let mut seen = from;
    let mut waiting = from;
    // Each pass removes one step from `waiting`, and a step enters it once.
    while waiting != 0 {
        let index = waiting.trailing_zeros() as usize;
        waiting &= waiting - 1;
        let new = leads_to[index] & !seen;
        seen |= new;
        waiting |= new;
    }
    seen
}
