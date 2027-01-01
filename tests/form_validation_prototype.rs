#![forbid(unsafe_code)]

#[path = "../src/form_validation_prototype.rs"]
mod form_validation_prototype;

use form_validation_prototype::{
    Error, Event, FieldKind, FieldSpec, Form, Id, MAX_FIELDS, MAX_TEXT_BYTES, MAX_WORK_UNITS,
    SubmitOutcome, Value,
};
use vilok::decimal::Decimal;

const NAME: Id = Id(1);
const AGE: Id = Id(2);
const NICKNAME: Id = Id(3);
const CONSENT: Id = Id(4);

fn decimal(text: &str) -> Decimal {
    Decimal::parse(text).unwrap()
}

fn signup_form() -> Form {
    Form::new(&[
        FieldSpec {
            id: NAME,
            label: "Name",
            kind: FieldKind::Text { required: true },
            initial: "Maya",
        },
        FieldSpec {
            id: AGE,
            label: "Age",
            kind: FieldKind::Number {
                required: true,
                minimum: Some(decimal("0")),
                maximum: Some(decimal("150")),
            },
            initial: "30",
        },
        FieldSpec {
            id: NICKNAME,
            label: "Nickname",
            kind: FieldKind::Text { required: false },
            initial: "",
        },
        FieldSpec {
            id: CONSENT,
            label: "Consent",
            kind: FieldKind::Boolean { required: true },
            initial: "true",
        },
    ])
    .unwrap()
}

fn submit(form: &mut Form) -> SubmitOutcome {
    form.dispatch(Event::Submit).unwrap().unwrap()
}

#[test]
fn invalid_number_and_empty_required_text_reject_atomically() {
    let mut form = signup_form();
    // A valid edit to one field must not commit while another is invalid.
    form.dispatch(Event::Edit(NAME, "  Asha  ")).unwrap();
    form.dispatch(Event::Edit(AGE, "thirty")).unwrap();
    form.dispatch(Event::Edit(NICKNAME, "   ")).unwrap();
    form.dispatch(Event::SetBoolean(CONSENT, false)).unwrap();

    assert_eq!(
        submit(&mut form),
        SubmitOutcome::Rejected {
            first_invalid: AGE,
            error_count: 2,
        }
    );
    assert_eq!(form.error(AGE).unwrap(), Some("Age must be a number."));
    assert_eq!(
        form.error(CONSENT).unwrap(),
        Some("Consent must be accepted.")
    );
    assert_eq!(form.error(NAME).unwrap(), None);
    assert_eq!(
        form.errors(),
        vec![
            (AGE, "Age must be a number."),
            (CONSENT, "Consent must be accepted."),
        ]
    );
    // Focus is predictable: first invalid field in declaration order.
    assert_eq!(form.focus(), AGE);
    // Previously committed state and every draft survive the rejection.
    assert_eq!(form.committed(NAME).unwrap(), &Value::Text("Maya".into()));
    assert_eq!(form.committed(AGE).unwrap(), &Value::Number(decimal("30")));
    assert_eq!(form.committed(CONSENT).unwrap(), &Value::Boolean(true));
    assert_eq!(form.draft(NAME).unwrap(), "  Asha  ");
    assert_eq!(form.draft(AGE).unwrap(), "thirty");

    // Empty required text is its own field error and takes focus priority
    // because Name is declared before Age.
    form.dispatch(Event::Edit(NAME, "   ")).unwrap();
    assert_eq!(
        submit(&mut form),
        SubmitOutcome::Rejected {
            first_invalid: NAME,
            error_count: 3,
        }
    );
    assert_eq!(form.error(NAME).unwrap(), Some("Name is required."));
    assert_eq!(form.focus(), NAME);
    assert_eq!(form.committed(NAME).unwrap(), &Value::Text("Maya".into()));
}

#[test]
fn correction_clears_stale_error_and_recovery_commits_all_fields() {
    let mut form = signup_form();
    form.dispatch(Event::Edit(NAME, "")).unwrap();
    form.dispatch(Event::Edit(AGE, "151")).unwrap();
    assert_eq!(
        submit(&mut form),
        SubmitOutcome::Rejected {
            first_invalid: NAME,
            error_count: 2,
        }
    );
    assert_eq!(
        form.error(AGE).unwrap(),
        Some("Age is above the allowed maximum.")
    );

    // Editing one field clears only that field's stale error.
    form.dispatch(Event::Edit(NAME, "Asha")).unwrap();
    assert_eq!(form.error(NAME).unwrap(), None);
    assert_eq!(
        form.error(AGE).unwrap(),
        Some("Age is above the allowed maximum.")
    );

    form.dispatch(Event::Edit(AGE, "31.5")).unwrap();
    assert_eq!(form.error(AGE).unwrap(), None);
    assert_eq!(submit(&mut form), SubmitOutcome::Committed);
    assert!(form.errors().is_empty());
    assert_eq!(form.committed(NAME).unwrap(), &Value::Text("Asha".into()));
    assert_eq!(
        form.committed(AGE).unwrap(),
        &Value::Number(decimal("31.5"))
    );
    // Optional blank text commits as Empty, not as an error.
    assert_eq!(form.committed(NICKNAME).unwrap(), &Value::Empty);
    assert_eq!(form.committed(CONSENT).unwrap(), &Value::Boolean(true));
}

#[test]
fn keyboard_focus_cycles_in_declaration_order() {
    let mut form = signup_form();
    assert_eq!(form.focus(), NAME);
    for expected in [AGE, NICKNAME, CONSENT, NAME] {
        form.dispatch(Event::Tab).unwrap();
        assert_eq!(form.focus(), expected);
    }
    form.dispatch(Event::ShiftTab).unwrap();
    assert_eq!(form.focus(), CONSENT);
}

#[test]
fn construction_and_event_bounds_are_enforced_without_mutating_state() {
    assert_eq!(Form::new(&[]).err(), Some(Error::EmptyForm));

    let too_many: Vec<FieldSpec> = (0..=MAX_FIELDS)
        .map(|index| FieldSpec {
            id: Id(index as u8),
            label: "Field",
            kind: FieldKind::Text { required: false },
            initial: "",
        })
        .collect();
    assert_eq!(Form::new(&too_many).err(), Some(Error::TooManyFields));

    let duplicate = [
        FieldSpec {
            id: NAME,
            label: "Name",
            kind: FieldKind::Text { required: true },
            initial: "Maya",
        },
        FieldSpec {
            id: NAME,
            label: "Again",
            kind: FieldKind::Text { required: true },
            initial: "Asha",
        },
    ];
    assert_eq!(Form::new(&duplicate).err(), Some(Error::DuplicateId(NAME)));

    let bad_range = [FieldSpec {
        id: AGE,
        label: "Age",
        kind: FieldKind::Number {
            required: true,
            minimum: Some(decimal("10")),
            maximum: Some(decimal("1")),
        },
        initial: "5",
    }];
    assert_eq!(Form::new(&bad_range).err(), Some(Error::InvalidRange(AGE)));

    let bad_initial = [FieldSpec {
        id: AGE,
        label: "Age",
        kind: FieldKind::Number {
            required: true,
            minimum: None,
            maximum: None,
        },
        initial: "thirty",
    }];
    assert_eq!(
        Form::new(&bad_initial).err(),
        Some(Error::InvalidInitial(AGE))
    );

    let mut form = signup_form();
    assert_eq!(
        form.dispatch(Event::Edit(Id(99), "x")).err(),
        Some(Error::UnknownId(Id(99)))
    );
    assert_eq!(
        form.dispatch(Event::Edit(CONSENT, "true")).err(),
        Some(Error::WrongKind(CONSENT))
    );
    assert_eq!(
        form.dispatch(Event::SetBoolean(NAME, true)).err(),
        Some(Error::WrongKind(NAME))
    );
    let oversized = "x".repeat(MAX_TEXT_BYTES + 1);
    assert_eq!(
        form.dispatch(Event::Edit(NAME, &oversized)).err(),
        Some(Error::TextTooLong(NAME))
    );
    assert_eq!(form.draft(NAME).unwrap(), "Maya");
    assert_eq!(form.committed(NAME).unwrap(), &Value::Text("Maya".into()));
}

#[test]
fn event_work_is_capped_and_rejection_preserves_state() {
    let mut form = signup_form();
    // Each edit costs one unit, so the budget allows exactly this many.
    for _ in 0..MAX_WORK_UNITS {
        form.dispatch(Event::Edit(NICKNAME, "ash")).unwrap();
    }
    assert_eq!(
        form.dispatch(Event::Edit(NICKNAME, "changed")).err(),
        Some(Error::WorkBudgetExceeded)
    );
    assert_eq!(
        form.dispatch(Event::Submit).err(),
        Some(Error::WorkBudgetExceeded)
    );
    assert_eq!(form.draft(NICKNAME).unwrap(), "ash");
    assert_eq!(form.committed(NICKNAME).unwrap(), &Value::Empty);
    assert_eq!(form.committed(NAME).unwrap(), &Value::Text("Maya".into()));
}
