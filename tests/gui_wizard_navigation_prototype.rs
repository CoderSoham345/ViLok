#![forbid(unsafe_code)]

// The wizard reuses this form; its own harness covers the parts unused here.
#[allow(dead_code)]
#[path = "../src/form_validation_prototype.rs"]
mod form_validation_prototype;
#[path = "../src/gui_wizard_navigation_prototype.rs"]
mod gui_wizard_navigation_prototype;

use form_validation_prototype::{
    Error as FormError, FieldKind, FieldSpec, Id, MAX_FIELDS, MAX_TEXT_BYTES, MAX_WORK_UNITS, Value,
};
use gui_wizard_navigation_prototype::{
    Cycles, EarlierInput, Error, Event, Limits, MAX_HISTORY, MAX_MOVES, MAX_ROUTES, MAX_STEPS,
    Outcome, Policy, Route, Status, StepId, StepSpec, Target, When, Wizard,
};
use vilok::decimal::Decimal;

// The measurement calculator: size, an optional unit conversion, then result
// settings. Conversion is skipped unless the first step asks for it.
const SIZE: StepId = StepId(1);
const CONVERSION: StepId = StepId(2);
const RESULT: StepId = StepId(3);

const WIDTH: Id = Id(1);
const CONVERT: Id = Id(2);
const FACTOR: Id = Id(1);
const UNIT: Id = Id(2);
const PLACES: Id = Id(1);

const POLICY: Policy = Policy {
    earlier_input: EarlierInput::Keep,
    cycles: Cycles::Refuse,
    limits: Limits {
        history: 2,
        moves: 20,
    },
};

fn decimal(text: &str) -> Decimal {
    Decimal::parse(text).unwrap()
}

fn number(id: Id, label: &'static str, minimum: &str, initial: &'static str) -> FieldSpec {
    FieldSpec {
        id,
        label,
        kind: FieldKind::Number {
            required: true,
            minimum: Some(decimal(minimum)),
            maximum: None,
        },
        initial,
    }
}

fn route(when: When, to: Target) -> Route {
    Route { when, to }
}

fn calculator() -> Vec<StepSpec> {
    vec![
        StepSpec {
            id: SIZE,
            title: "Size".into(),
            fields: vec![
                number(WIDTH, "Width", "0.01", "1"),
                FieldSpec {
                    id: CONVERT,
                    label: "Convert units",
                    kind: FieldKind::Boolean { required: false },
                    initial: "false",
                },
            ],
            unanswered: vec![WIDTH],
            routes: vec![
                route(When::BooleanIs(CONVERT, true), Target::Step(CONVERSION)),
                route(When::Always, Target::Step(RESULT)),
            ],
        },
        StepSpec {
            id: CONVERSION,
            title: "Conversion".into(),
            fields: vec![
                number(FACTOR, "Factor", "0.01", "1"),
                FieldSpec {
                    id: UNIT,
                    label: "Unit",
                    kind: FieldKind::Text { required: false },
                    initial: "",
                },
            ],
            unanswered: vec![FACTOR],
            routes: vec![route(When::Always, Target::Step(RESULT))],
        },
        StepSpec {
            id: RESULT,
            title: "Result".into(),
            fields: vec![number(PLACES, "Decimal places", "0", "2")],
            unanswered: vec![],
            routes: vec![route(When::Always, Target::Finish)],
        },
    ]
}

/// The calculator with an extra route from the result back to the first step.
fn looping_calculator() -> Vec<StepSpec> {
    let mut steps = calculator();
    steps[2].routes.insert(
        0,
        route(
            When::NumberAtLeast(PLACES, decimal("10")),
            Target::Step(SIZE),
        ),
    );
    steps
}

fn looping(visits: usize, earlier_input: EarlierInput) -> Policy {
    Policy {
        earlier_input,
        cycles: Cycles::AtMost(visits),
        limits: Limits {
            history: MAX_HISTORY,
            moves: MAX_MOVES,
        },
    }
}

fn step(id: u8, routes: Vec<Route>) -> StepSpec {
    StepSpec {
        id: StepId(id),
        title: format!("Step {id}"),
        fields: vec![number(Id(1), "Amount", "0", "0")],
        unanswered: vec![],
        routes,
    }
}

fn to(id: u8) -> Vec<Route> {
    vec![route(When::Always, Target::Step(StepId(id)))]
}

fn finish() -> Vec<Route> {
    vec![route(When::Always, Target::Finish)]
}

fn refused(steps: Vec<StepSpec>, policy: Policy) -> Error {
    Wizard::new(steps, policy).err().expect("must be refused")
}

fn edit(wizard: &mut Wizard, on: StepId, id: Id, text: &str) {
    assert_eq!(
        wizard.dispatch(on, Event::Edit(id, text)),
        Ok(Outcome::Edited)
    );
}

fn convert(wizard: &mut Wizard, value: bool) {
    assert_eq!(
        wizard.dispatch(SIZE, Event::SetBoolean(CONVERT, value)),
        Ok(Outcome::Edited)
    );
}

fn next(wizard: &mut Wizard, on: StepId, expected: StepId) {
    assert_eq!(
        wizard.dispatch(on, Event::Next),
        Ok(Outcome::Moved(expected))
    );
}

fn back(wizard: &mut Wizard, on: StepId, expected: StepId) {
    assert_eq!(
        wizard.dispatch(on, Event::Back),
        Ok(Outcome::Moved(expected))
    );
}

fn draft(wizard: &Wizard, id: Id) -> String {
    wizard.current().unwrap().1.draft(id).unwrap().to_owned()
}

fn answers(wizard: &Wizard) -> Vec<(StepId, Id, Value)> {
    wizard
        .answers()
        .expect("finished")
        .into_iter()
        .map(|answer| (answer.step, answer.field, answer.value.clone()))
        .collect()
}

fn num(text: &str) -> Value {
    Value::Number(decimal(text))
}

/// Everything a host can see, used to prove that a refusal changed nothing.
fn snapshot(wizard: &Wizard) -> String {
    let current = wizard.current().map(|(title, form)| {
        let fields: Vec<_> = (0..=u8::MAX)
            .filter_map(|id| {
                let id = Id(id);
                Some((id, form.draft(id).ok()?, form.committed(id).ok()?))
            })
            .collect();
        format!("{title} {:?} {:?} {fields:?}", form.focus(), form.errors())
    });
    format!(
        "{:?} {:?} {:?} {} {current:?}",
        wizard.status(),
        wizard.history(),
        wizard.answers(),
        wizard.moves_left(),
    )
}

fn refuses_unchanged(wizard: &mut Wizard, on: StepId, event: Event<'_>, expected: Error) {
    let before = snapshot(wizard);
    assert_eq!(wizard.dispatch(on, event), Err(expected));
    assert_eq!(snapshot(wizard), before);
}

#[test]
fn conversion_branch_visits_all_three_steps() {
    let mut wizard = Wizard::new(calculator(), POLICY).unwrap();
    assert_eq!(wizard.status(), Status::Editing(SIZE));
    assert_eq!(wizard.current().unwrap().0, "Size");
    edit(&mut wizard, SIZE, WIDTH, " 12.5 ");
    convert(&mut wizard, true);
    next(&mut wizard, SIZE, CONVERSION);
    edit(&mut wizard, CONVERSION, FACTOR, "2.54");
    next(&mut wizard, CONVERSION, RESULT);
    assert_eq!(wizard.history(), [SIZE, CONVERSION]);
    assert_eq!(wizard.answers(), None);
    assert_eq!(wizard.dispatch(RESULT, Event::Next), Ok(Outcome::Finished));

    assert_eq!(wizard.status(), Status::Finished);
    assert_eq!(wizard.moves_left(), 17);
    assert_eq!(
        answers(&wizard),
        [
            (SIZE, WIDTH, num("12.5")),
            (SIZE, CONVERT, Value::Boolean(true)),
            (CONVERSION, FACTOR, num("2.54")),
            (CONVERSION, UNIT, Value::Empty),
            (RESULT, PLACES, num("2")),
        ]
    );
}

#[test]
fn plain_branch_skips_conversion() {
    let mut wizard = Wizard::new(calculator(), POLICY).unwrap();
    edit(&mut wizard, SIZE, WIDTH, "3");
    next(&mut wizard, SIZE, RESULT);
    assert_eq!(wizard.history(), [SIZE]);
    wizard.dispatch(RESULT, Event::Next).unwrap();
    assert_eq!(
        answers(&wizard),
        [
            (SIZE, WIDTH, num("3")),
            (SIZE, CONVERT, Value::Boolean(false)),
            (RESULT, PLACES, num("2")),
        ]
    );
}

#[test]
fn a_skipped_required_field_keeps_the_user_on_the_step() {
    let mut wizard = Wizard::new(calculator(), POLICY).unwrap();
    convert(&mut wizard, true);
    let rejected = Ok(Outcome::Rejected {
        first_invalid: WIDTH,
        error_count: 1,
    });
    assert_eq!(wizard.dispatch(SIZE, Event::Next), rejected);
    assert_eq!(wizard.status(), Status::Editing(SIZE));
    assert!(wizard.history().is_empty());
    assert_eq!(wizard.moves_left(), 19);
    let form = wizard.current().unwrap().1;
    assert_eq!(form.focus(), WIDTH);
    assert_eq!(form.error(WIDTH), Ok(Some("Width is required.")));
    // The other field was valid, but nothing in the step was accepted.
    assert_eq!(form.draft(CONVERT), Ok("true"));
    assert_eq!(form.committed(CONVERT), Ok(&Value::Boolean(false)));

    edit(&mut wizard, SIZE, WIDTH, "0");
    assert_eq!(wizard.dispatch(SIZE, Event::Next), rejected);
    edit(&mut wizard, SIZE, WIDTH, "4");
    next(&mut wizard, SIZE, CONVERSION);
}

#[test]
fn going_back_to_change_the_branch_drops_the_old_branch_answers() {
    let mut wizard = Wizard::new(calculator(), POLICY).unwrap();
    edit(&mut wizard, SIZE, WIDTH, "5");
    convert(&mut wizard, true);
    next(&mut wizard, SIZE, CONVERSION);
    edit(&mut wizard, CONVERSION, FACTOR, "2");
    next(&mut wizard, CONVERSION, RESULT);
    back(&mut wizard, RESULT, CONVERSION);
    assert_eq!(draft(&wizard, FACTOR), "2");
    back(&mut wizard, CONVERSION, SIZE);
    assert_eq!(draft(&wizard, WIDTH), "5");
    assert!(wizard.history().is_empty());

    edit(&mut wizard, SIZE, WIDTH, "6");
    convert(&mut wizard, false);
    next(&mut wizard, SIZE, RESULT);
    wizard.dispatch(RESULT, Event::Next).unwrap();
    assert_eq!(
        answers(&wizard),
        [
            (SIZE, WIDTH, num("6")),
            (SIZE, CONVERT, Value::Boolean(false)),
            (RESULT, PLACES, num("2")),
        ]
    );
}

#[test]
fn earlier_input_follows_the_declared_policy() {
    for (earlier_input, factor, unit) in [
        (EarlierInput::Keep, "not a number", "cm"),
        (EarlierInput::StartFresh, "", ""),
    ] {
        let mut wizard = Wizard::new(
            calculator(),
            Policy {
                earlier_input,
                ..POLICY
            },
        )
        .unwrap();
        edit(&mut wizard, SIZE, WIDTH, "5");
        convert(&mut wizard, true);
        next(&mut wizard, SIZE, CONVERSION);
        edit(&mut wizard, CONVERSION, FACTOR, "not a number");
        edit(&mut wizard, CONVERSION, UNIT, "cm");
        // Going back never needs a valid step.
        back(&mut wizard, CONVERSION, SIZE);
        // The accepted step keeps its answers under both policies.
        assert_eq!(draft(&wizard, WIDTH), "5");
        assert_eq!(draft(&wizard, CONVERT), "true");

        next(&mut wizard, SIZE, CONVERSION);
        assert_eq!(draft(&wizard, FACTOR), factor);
        assert_eq!(draft(&wizard, UNIT), unit);
        // Kept input is only a draft: it is checked again before moving on.
        assert!(matches!(
            wizard.dispatch(CONVERSION, Event::Next),
            Ok(Outcome::Rejected {
                first_invalid: FACTOR,
                error_count: 1
            })
        ));
    }
}

#[test]
fn cancelling_drops_all_input_and_closes_the_wizard() {
    let mut wizard = Wizard::new(calculator(), POLICY).unwrap();
    edit(&mut wizard, SIZE, WIDTH, "5");
    next(&mut wizard, SIZE, RESULT);
    assert_eq!(wizard.cancel(), Ok(()));
    assert_eq!(wizard.status(), Status::Cancelled);
    assert!(wizard.current().is_none());
    assert!(wizard.history().is_empty());
    assert_eq!(wizard.answers(), None);
    for event in [Event::Next, Event::Back, Event::Edit(PLACES, "1")] {
        refuses_unchanged(&mut wizard, RESULT, event, Error::Closed);
    }
    assert_eq!(wizard.cancel(), Err(Error::Closed));
}

#[test]
fn a_finished_wizard_cannot_be_changed_or_cancelled() {
    let mut wizard = Wizard::new(vec![step(1, finish())], POLICY).unwrap();
    wizard.dispatch(StepId(1), Event::Next).unwrap();
    for event in [Event::Next, Event::Back, Event::Edit(Id(1), "9")] {
        refuses_unchanged(&mut wizard, StepId(1), event, Error::Closed);
    }
    assert_eq!(wizard.cancel(), Err(Error::Closed));
    assert_eq!(answers(&wizard), [(StepId(1), Id(1), num("0"))]);
    assert!(wizard.current().is_none());
    assert!(wizard.history().is_empty());
}

#[test]
fn invalid_events_change_nothing() {
    let mut wizard = Wizard::new(calculator(), POLICY).unwrap();
    refuses_unchanged(&mut wizard, SIZE, Event::Back, Error::AtFirstStep);
    refuses_unchanged(
        &mut wizard,
        StepId(99),
        Event::Next,
        Error::NotCurrentStep(StepId(99)),
    );
    for (event, error) in [
        (Event::Edit(Id(9), "1"), FormError::UnknownId(Id(9))),
        (Event::Edit(CONVERT, "true"), FormError::WrongKind(CONVERT)),
        (Event::SetBoolean(WIDTH, true), FormError::WrongKind(WIDTH)),
        (
            Event::Edit(WIDTH, &"1".repeat(MAX_TEXT_BYTES + 1)),
            FormError::TextTooLong(WIDTH),
        ),
    ] {
        refuses_unchanged(&mut wizard, SIZE, event, Error::Form(SIZE, error));
    }

    // A second click on Next must not submit the step that just opened.
    edit(&mut wizard, SIZE, WIDTH, "1");
    next(&mut wizard, SIZE, RESULT);
    refuses_unchanged(&mut wizard, SIZE, Event::Next, Error::NotCurrentStep(SIZE));
    // Width and Decimal places share an ID, so a late edit must be refused too.
    refuses_unchanged(
        &mut wizard,
        SIZE,
        Event::Edit(WIDTH, "7"),
        Error::NotCurrentStep(SIZE),
    );
}

#[test]
fn a_loop_is_refused_unless_the_policy_allows_it() {
    assert_eq!(refused(looping_calculator(), POLICY), Error::Cycle(SIZE));
    let mut itself = step(1, finish());
    itself.routes.insert(
        0,
        route(
            When::NumberAtLeast(Id(1), decimal("1")),
            Target::Step(StepId(1)),
        ),
    );
    assert_eq!(refused(vec![itself], POLICY), Error::Cycle(StepId(1)));
}

#[test]
fn repeated_visits_keep_their_own_answers_up_to_the_exact_limit() {
    let mut wizard = Wizard::new(looping_calculator(), looping(2, EarlierInput::Keep)).unwrap();
    edit(&mut wizard, SIZE, WIDTH, "1");
    next(&mut wizard, SIZE, RESULT);
    edit(&mut wizard, RESULT, PLACES, "10");
    next(&mut wizard, RESULT, SIZE);
    assert_eq!(draft(&wizard, WIDTH), "1");
    edit(&mut wizard, SIZE, WIDTH, "2");
    next(&mut wizard, SIZE, RESULT);
    assert_eq!(wizard.history(), [SIZE, RESULT, SIZE]);
    assert_eq!(draft(&wizard, PLACES), "10");

    // A third visit to Size is one too many. The user can still answer
    // differently and leave.
    refuses_unchanged(&mut wizard, RESULT, Event::Next, Error::VisitLimit(SIZE));
    edit(&mut wizard, RESULT, PLACES, "3");
    wizard.dispatch(RESULT, Event::Next).unwrap();
    assert_eq!(
        answers(&wizard),
        [
            (SIZE, WIDTH, num("1")),
            (SIZE, CONVERT, Value::Boolean(false)),
            (RESULT, PLACES, num("10")),
            (SIZE, WIDTH, num("2")),
            (SIZE, CONVERT, Value::Boolean(false)),
            (RESULT, PLACES, num("3")),
        ]
    );
}

#[test]
fn going_back_frees_a_visit_and_restores_that_visit() {
    let mut wizard =
        Wizard::new(looping_calculator(), looping(2, EarlierInput::StartFresh)).unwrap();
    edit(&mut wizard, SIZE, WIDTH, "1");
    next(&mut wizard, SIZE, RESULT);
    edit(&mut wizard, RESULT, PLACES, "10");
    next(&mut wizard, RESULT, SIZE);
    assert_eq!(draft(&wizard, WIDTH), "");
    edit(&mut wizard, SIZE, WIDTH, "2");
    back(&mut wizard, SIZE, RESULT);
    back(&mut wizard, RESULT, SIZE);
    // The first visit's answer, not the one typed on the second visit.
    assert_eq!(draft(&wizard, WIDTH), "1");
    next(&mut wizard, SIZE, RESULT);
    edit(&mut wizard, RESULT, PLACES, "10");
    next(&mut wizard, RESULT, SIZE);
}

#[test]
fn a_step_that_leads_to_itself_follows_the_input_policy() {
    for (earlier_input, expected) in [(EarlierInput::Keep, "5"), (EarlierInput::StartFresh, "0")] {
        let mut itself = step(1, finish());
        itself.routes.insert(
            0,
            route(
                When::NumberAtLeast(Id(1), decimal("5")),
                Target::Step(StepId(1)),
            ),
        );
        let mut wizard = Wizard::new(vec![itself], looping(2, earlier_input)).unwrap();
        edit(&mut wizard, StepId(1), Id(1), "5");
        next(&mut wizard, StepId(1), StepId(1));
        assert_eq!(draft(&wizard, Id(1)), expected);
    }
}

#[test]
fn history_limit_is_exact_and_refuses_without_accepting_the_step() {
    let with_history = |history| Policy {
        limits: Limits { history, moves: 20 },
        ..POLICY
    };
    let mut wizard = Wizard::new(calculator(), with_history(1)).unwrap();
    edit(&mut wizard, SIZE, WIDTH, "5");
    convert(&mut wizard, true);
    next(&mut wizard, SIZE, CONVERSION);
    edit(&mut wizard, CONVERSION, FACTOR, "2");
    refuses_unchanged(&mut wizard, CONVERSION, Event::Next, Error::HistoryFull);
    // An invalid step is reported as invalid first; history is not involved.
    edit(&mut wizard, CONVERSION, FACTOR, "");
    assert!(matches!(
        wizard.dispatch(CONVERSION, Event::Next),
        Ok(Outcome::Rejected { .. })
    ));
    // The shorter branch fits.
    back(&mut wizard, CONVERSION, SIZE);
    convert(&mut wizard, false);
    next(&mut wizard, SIZE, RESULT);
    assert_eq!(wizard.dispatch(RESULT, Event::Next), Ok(Outcome::Finished));

    // No history at all is enough for a single step.
    let mut single = Wizard::new(vec![step(1, finish())], with_history(0)).unwrap();
    assert_eq!(
        single.dispatch(StepId(1), Event::Next),
        Ok(Outcome::Finished)
    );
    let mut double = Wizard::new(vec![step(1, to(2)), step(2, finish())], with_history(0)).unwrap();
    refuses_unchanged(&mut double, StepId(1), Event::Next, Error::HistoryFull);
}

#[test]
fn move_limit_is_exact_and_still_allows_edits_and_cancel() {
    let with_moves = |moves| Policy {
        limits: Limits { history: 2, moves },
        ..POLICY
    };
    let mut wizard = Wizard::new(calculator(), with_moves(3)).unwrap();
    // A rejected Next costs a move, and so does Back. Refused calls do not.
    assert!(matches!(
        wizard.dispatch(SIZE, Event::Next),
        Ok(Outcome::Rejected { .. })
    ));
    edit(&mut wizard, SIZE, WIDTH, "5");
    next(&mut wizard, SIZE, RESULT);
    refuses_unchanged(&mut wizard, SIZE, Event::Next, Error::NotCurrentStep(SIZE));
    back(&mut wizard, RESULT, SIZE);
    assert_eq!(wizard.moves_left(), 0);
    refuses_unchanged(&mut wizard, SIZE, Event::Next, Error::MovesUsedUp);
    edit(&mut wizard, SIZE, WIDTH, "6");
    assert_eq!(wizard.cancel(), Ok(()));

    let mut wizard = Wizard::new(calculator(), with_moves(1)).unwrap();
    edit(&mut wizard, SIZE, WIDTH, "5");
    next(&mut wizard, SIZE, RESULT);
    refuses_unchanged(&mut wizard, RESULT, Event::Back, Error::MovesUsedUp);

    // Finishing on the very last move works.
    let mut wizard = Wizard::new(calculator(), with_moves(2)).unwrap();
    edit(&mut wizard, SIZE, WIDTH, "5");
    next(&mut wizard, SIZE, RESULT);
    assert_eq!(wizard.dispatch(RESULT, Event::Next), Ok(Outcome::Finished));
}

#[test]
fn a_used_up_form_budget_refuses_next_but_leaves_a_way_out() {
    let mut wizard = Wizard::new(calculator(), POLICY).unwrap();
    edit(&mut wizard, SIZE, WIDTH, "5");
    next(&mut wizard, SIZE, RESULT);
    // Result has one field, so a submit costs two units. Leave exactly one.
    for _ in 0..MAX_WORK_UNITS - 1 {
        edit(&mut wizard, RESULT, PLACES, "1");
    }
    let used_up = Error::Form(RESULT, FormError::WorkBudgetExceeded);
    refuses_unchanged(&mut wizard, RESULT, Event::Next, used_up);
    edit(&mut wizard, RESULT, PLACES, "1");
    refuses_unchanged(&mut wizard, RESULT, Event::Edit(PLACES, "2"), used_up);
    back(&mut wizard, RESULT, SIZE);
    next(&mut wizard, SIZE, RESULT);
    assert_eq!(draft(&wizard, PLACES), "1");
    assert_eq!(wizard.dispatch(RESULT, Event::Next), Ok(Outcome::Finished));
}

#[test]
fn route_conditions_use_accepted_values_and_the_first_match() {
    let fields = vec![
        FieldSpec {
            id: Id(1),
            label: "Shape",
            kind: FieldKind::Text { required: false },
            initial: "",
        },
        FieldSpec {
            id: Id(2),
            label: "Amount",
            kind: FieldKind::Number {
                required: false,
                minimum: None,
                maximum: None,
            },
            initial: "",
        },
    ];
    let start = StepSpec {
        fields,
        ..step(
            1,
            vec![
                route(
                    When::TextIs(Id(1), "circle".into()),
                    Target::Step(StepId(2)),
                ),
                route(
                    When::NumberAtLeast(Id(2), decimal("10")),
                    Target::Step(StepId(3)),
                ),
                route(When::Always, Target::Step(StepId(4))),
            ],
        )
    };
    let steps = vec![
        start,
        step(2, finish()),
        step(3, finish()),
        step(4, finish()),
    ];
    for (shape, amount, expected) in [
        (" circle ", "10", 2),
        ("Circle", "10.0", 3),
        ("", "9.99", 4),
        ("", "", 4),
    ] {
        let mut wizard = Wizard::new(steps.clone(), POLICY).unwrap();
        edit(&mut wizard, StepId(1), Id(1), shape);
        edit(&mut wizard, StepId(1), Id(2), amount);
        next(&mut wizard, StepId(1), StepId(expected));
    }
}

#[test]
fn declared_steps_are_checked_before_the_wizard_opens() {
    type Change = fn(&mut Vec<StepSpec>);
    let cases: [(Change, Error); 18] = [
        (|s| s.clear(), Error::NoSteps),
        (|s| s[1].id = SIZE, Error::DuplicateStep(SIZE)),
        (|s| s[0].title = " ".into(), Error::InvalidTitle(SIZE)),
        (
            |s| s[0].title = "x".repeat(MAX_TEXT_BYTES + 1),
            Error::InvalidTitle(SIZE),
        ),
        (
            |s| s[1].fields.clear(),
            Error::Form(CONVERSION, FormError::EmptyForm),
        ),
        (
            |s| s[0].fields[0].initial = "",
            Error::Form(SIZE, FormError::InvalidInitial(WIDTH)),
        ),
        (
            |s| s[0].unanswered.push(Id(9)),
            Error::Form(SIZE, FormError::UnknownId(Id(9))),
        ),
        (
            |s| s[0].unanswered.push(WIDTH),
            Error::DuplicateUnanswered(SIZE, WIDTH),
        ),
        (|s| s[2].routes.clear(), Error::InvalidFallback(RESULT)),
        (
            |s| {
                s[0].routes.pop();
            },
            Error::InvalidFallback(SIZE),
        ),
        (|s| s[0].routes.reverse(), Error::InvalidFallback(SIZE)),
        (
            |s| s[2].routes[0].to = Target::Step(StepId(9)),
            Error::UnknownTarget(RESULT, StepId(9)),
        ),
        (
            |s| s[0].routes[0].when = When::BooleanIs(WIDTH, true),
            Error::InvalidCondition(SIZE, WIDTH),
        ),
        (
            |s| s[0].routes[0].when = When::NumberAtLeast(CONVERT, Decimal::ZERO),
            Error::InvalidCondition(SIZE, CONVERT),
        ),
        (
            |s| s[0].routes[0].when = When::TextIs(Id(9), "x".into()),
            Error::InvalidCondition(SIZE, Id(9)),
        ),
        (
            |s| s[0].routes[0].to = Target::Step(RESULT),
            Error::Unreachable(CONVERSION),
        ),
        (
            |s| s[2].routes = to(CONVERSION.0),
            Error::CannotFinish(SIZE),
        ),
        (|s| s[2].id = StepId(9), Error::UnknownTarget(SIZE, RESULT)),
    ];
    for (index, (change, expected)) in cases.into_iter().enumerate() {
        let mut steps = calculator();
        change(&mut steps);
        assert_eq!(refused(steps, POLICY), expected, "case {index}");
    }

    // Text that accepted input can never equal.
    for wanted in ["", " cm", &"x".repeat(MAX_TEXT_BYTES + 1)] {
        let mut steps = calculator();
        steps[1].routes.insert(
            0,
            route(When::TextIs(UNIT, wanted.into()), Target::Step(RESULT)),
        );
        assert_eq!(
            refused(steps, POLICY),
            Error::InvalidCondition(CONVERSION, UNIT)
        );
    }
}

#[test]
fn conditions_a_field_can_never_meet_are_refused() {
    let with = |kind, initial, when| {
        let mut first = step(1, vec![route(when, Target::Finish)]);
        first.routes.extend(finish());
        first.fields[0].kind = kind;
        first.fields[0].initial = initial;
        Wizard::new(vec![first], POLICY).map(|_| ())
    };
    let never = Err(Error::InvalidCondition(StepId(1), Id(1)));
    for (required, wanted, expected) in [
        (true, true, Ok(())),
        (true, false, never),
        (false, false, Ok(())),
    ] {
        let kind = FieldKind::Boolean { required };
        assert_eq!(with(kind, "true", When::BooleanIs(Id(1), wanted)), expected);
    }
    for (least, expected) in [("5", Ok(())), ("5.01", never)] {
        let kind = FieldKind::Number {
            required: true,
            minimum: None,
            maximum: Some(decimal("5")),
        };
        assert_eq!(
            with(kind, "0", When::NumberAtLeast(Id(1), decimal(least))),
            expected
        );
    }
}

#[test]
fn a_loop_with_no_way_out_is_refused_even_when_loops_are_allowed() {
    let steps = vec![
        step(
            1,
            vec![
                route(When::NumberAtLeast(Id(1), decimal("1")), Target::Finish),
                route(When::Always, Target::Step(StepId(2))),
            ],
        ),
        step(2, to(3)),
        step(3, to(2)),
    ];
    assert_eq!(
        refused(steps, looping(2, EarlierInput::Keep)),
        Error::CannotFinish(StepId(2))
    );
}

#[test]
fn policy_limits_are_checked_at_their_exact_edges() {
    let build = |history, moves, cycles| {
        Wizard::new(
            calculator(),
            Policy {
                earlier_input: EarlierInput::Keep,
                cycles,
                limits: Limits { history, moves },
            },
        )
        .map(|_| ())
    };
    let invalid = Err(Error::InvalidLimits);
    let refuse = Cycles::Refuse;
    assert_eq!(build(MAX_HISTORY, MAX_MOVES, refuse), Ok(()));
    assert_eq!(build(0, 1, refuse), Ok(()));
    assert_eq!(build(MAX_HISTORY + 1, 1, refuse), invalid);
    assert_eq!(build(0, 0, refuse), invalid);
    assert_eq!(build(0, MAX_MOVES + 1, refuse), invalid);
    assert_eq!(build(0, 1, Cycles::AtMost(1)), invalid);
    assert_eq!(build(0, 1, Cycles::AtMost(2)), Ok(()));
    assert_eq!(build(0, 1, Cycles::AtMost(MAX_HISTORY + 1)), Ok(()));
    assert_eq!(build(0, 1, Cycles::AtMost(MAX_HISTORY + 2)), invalid);
}

#[test]
fn the_largest_declared_wizard_works_and_one_more_is_refused() {
    let last = MAX_STEPS as u8;
    let chain = |count: u8| -> Vec<StepSpec> {
        (1..=count)
            .map(|id| step(id, if id == count { finish() } else { to(id + 1) }))
            .collect()
    };
    assert_eq!(
        refused(chain(last + 1), looping(2, EarlierInput::Keep)),
        Error::TooManySteps
    );

    let mut steps = chain(last);
    steps[0].title = "x".repeat(MAX_TEXT_BYTES);
    steps[0].fields = (1..=MAX_FIELDS as u8)
        .map(|id| number(Id(id), "Amount", "0", "0"))
        .collect();
    steps[0].unanswered = (1..=MAX_FIELDS as u8).map(Id).collect();
    let fallback = steps[0].routes.remove(0);
    steps[0].routes = vec![
        route(
            When::NumberAtLeast(Id(1), decimal("1")),
            Target::Step(StepId(2))
        );
        MAX_ROUTES - 1
    ];
    steps[0].routes.push(fallback);
    let mut too_many = steps.clone();
    let extra = too_many[0].routes[0].clone();
    too_many[0].routes.insert(0, extra);
    let policy = looping(2, EarlierInput::Keep);
    assert_eq!(refused(too_many, policy), Error::TooManyRoutes(StepId(1)));

    let mut wizard = Wizard::new(steps, policy).unwrap();
    for id in 1..=MAX_FIELDS as u8 {
        edit(&mut wizard, StepId(1), Id(id), "1");
    }
    for id in 1..last {
        next(&mut wizard, StepId(id), StepId(id + 1));
    }
    assert_eq!(wizard.history().len(), MAX_STEPS - 1);
    assert_eq!(
        wizard.dispatch(StepId(last), Event::Next),
        Ok(Outcome::Finished)
    );
    assert_eq!(answers(&wizard).len(), MAX_FIELDS + MAX_STEPS - 1);
}

#[test]
fn the_largest_history_and_move_count_are_usable() {
    let mut itself = step(1, finish());
    itself.routes.insert(
        0,
        route(
            When::NumberAtLeast(Id(1), decimal("1")),
            Target::Step(StepId(1)),
        ),
    );
    let on = StepId(1);
    let mut wizard =
        Wizard::new(vec![itself], looping(MAX_HISTORY + 1, EarlierInput::Keep)).unwrap();
    edit(&mut wizard, on, Id(1), "1");
    for _ in 0..MAX_HISTORY {
        next(&mut wizard, on, on);
    }
    assert_eq!(wizard.history().len(), MAX_HISTORY);
    refuses_unchanged(&mut wizard, on, Event::Next, Error::HistoryFull);
    while wizard.moves_left() > 0 {
        back(&mut wizard, on, on);
        if wizard.moves_left() > 0 {
            next(&mut wizard, on, on);
        }
    }
    refuses_unchanged(&mut wizard, on, Event::Back, Error::MovesUsedUp);
}
