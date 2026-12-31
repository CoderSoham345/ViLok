#![forbid(unsafe_code)]

#[path = "../src/window_prototype.rs"]
mod window_prototype;

use vilok::decimal::Decimal;
use window_prototype::{
    Action, Error, Event, Id, Kind, MAX_CONTROLS, MAX_TEXT_BYTES, Spec, UnitConversion, Value,
    Window,
};

fn spec(id: u8, label: &'static str, kind: Kind) -> Spec {
    Spec {
        id: Id(id),
        label,
        kind,
    }
}
fn greet() -> Kind {
    Kind::Button(Action::Greet {
        name: Id(1),
        output: Id(2),
    })
}
fn greeter() -> Window {
    Window::new(&[
        spec(1, "Your name", Kind::TextBox),
        spec(2, "Greeting", Kind::TextOutput),
        spec(3, "Say hello", greet()),
    ])
    .unwrap()
}
fn calculator() -> Window {
    Window::new(&[
        spec(1, "First", Kind::NumberBox),
        spec(2, "Second", Kind::NumberBox),
        spec(
            3,
            "Add",
            Kind::Button(Action::Add {
                a: Id(1),
                b: Id(2),
                output: Id(5),
            }),
        ),
        spec(
            4,
            "Subtract",
            Kind::Button(Action::Subtract {
                a: Id(1),
                b: Id(2),
                output: Id(5),
            }),
        ),
        spec(5, "Result", Kind::NumberOutput),
    ])
    .unwrap()
}

#[test]
fn greeting_by_keyboard_uses_current_input_and_skips_output() {
    let mut w = greeter();
    assert_eq!(w.focus(), Some(Id(1)));
    assert_eq!(w.label(Id(1)), Ok("Your name"));
    for e in [Event::Edit(Id(1), "মায়া"), Event::Enter, Event::Tab] {
        w.dispatch(e).unwrap();
    }
    assert_eq!(w.value(Id(2)), Ok(&Value::Text(String::new())));
    assert_eq!(w.focus(), Some(Id(3)));
    w.dispatch(Event::Enter).unwrap();
    assert_eq!(w.value(Id(2)), Ok(&Value::Text("Hello, মায়া".into())));
    w.dispatch(Event::Tab).unwrap();
    assert_eq!(w.focus(), Some(Id(1)));
}
#[test]
fn calculator_preserves_event_order_and_invalid_draft_until_repaired() {
    let mut w = calculator();
    for e in [
        Event::Edit(Id(1), "0.1"),
        Event::Edit(Id(2), "0.2"),
        Event::Activate(Id(3)),
        Event::Edit(Id(2), "oops"),
    ] {
        w.dispatch(e).unwrap();
    }
    let n = |s| Value::Number(Decimal::parse(s).unwrap());
    assert_eq!(w.value(Id(5)), Ok(&n("0.3")));
    assert_eq!(
        w.value(Id(2)),
        Ok(&Value::NumberInput {
            draft: "oops".into(),
            parsed: None
        })
    );
    assert_eq!(
        w.dispatch(Event::Activate(Id(4))),
        Err(Error::InvalidNumber(Id(2)))
    );
    assert_eq!(w.value(Id(5)), Ok(&n("0.3")));
    w.dispatch(Event::Edit(Id(2), "0.05")).unwrap();
    w.dispatch(Event::Activate(Id(4))).unwrap();
    assert_eq!(w.value(Id(5)), Ok(&n("0.05")));
}
#[test]
fn overflow_leaves_previous_result_untouched() {
    let mut w = calculator();
    // Largest positive whole input accepted by the exact-decimal type.
    w.dispatch(Event::Edit(Id(1), &i64::MAX.to_string()))
        .unwrap();
    w.dispatch(Event::Edit(Id(2), "1")).unwrap();
    assert_eq!(w.dispatch(Event::Activate(Id(3))), Err(Error::Arithmetic));
    assert_eq!(w.value(Id(5)), Ok(&Value::Number(Decimal::ZERO)));
}
#[test]
fn invalid_declarations_are_rejected_before_events() {
    assert!(matches!(
        Window::new(&[
            spec(1, "Name", Kind::TextBox),
            spec(1, "Output", Kind::TextOutput)
        ]),
        Err(Error::DuplicateId(Id(1)))
    ));
    assert!(matches!(
        Window::new(&[spec(3, "Say hello", greet())]),
        Err(Error::UnknownId(Id(1)))
    ));
    assert!(matches!(
        Window::new(&[
            spec(1, "Name", Kind::NumberBox),
            spec(2, "Greeting", Kind::TextOutput),
            spec(3, "Say hello", greet())
        ]),
        Err(Error::WrongKind(Id(1)))
    ));
    assert!(matches!(
        Window::new(&[spec(3, "Go", greet()), spec(4, "Go", greet())]),
        Err(Error::DuplicateButtonLabel)
    ));
    assert!(matches!(
        Window::new(&[spec(1, "  ", Kind::TextBox)]),
        Err(Error::InvalidLabel)
    ));
}
#[test]
fn disabled_focus_wraps_or_becomes_empty_and_escape_does_not_close() {
    let mut w = greeter();
    w.dispatch(Event::Enable(Id(1), false)).unwrap();
    assert_eq!(w.focus(), Some(Id(3)));
    assert_eq!(
        w.dispatch(Event::Edit(Id(1), "x")),
        Err(Error::Disabled(Id(1)))
    );
    w.dispatch(Event::Enable(Id(3), false)).unwrap();
    assert_eq!(w.focus(), None);
    for e in [Event::Escape, Event::Tab, Event::Enter] {
        w.dispatch(e).unwrap();
    }
    assert_eq!(w.focus(), None);
    assert_eq!(
        w.dispatch(Event::Activate(Id(3))),
        Err(Error::Disabled(Id(3)))
    );
    w.dispatch(Event::Enable(Id(1), true)).unwrap();
    assert_eq!(w.focus(), Some(Id(1)));
    assert_eq!(
        w.dispatch(Event::Edit(Id(2), "x")),
        Err(Error::WrongKind(Id(2)))
    );
}
#[test]
fn closing_detaches_focus_and_rejects_later_events_without_changes() {
    let mut w = greeter();
    w.dispatch(Event::Edit(Id(1), "before")).unwrap();
    w.dispatch(Event::Close).unwrap();
    assert_eq!(w.focus(), None);
    for e in [Event::Edit(Id(1), "after"), Event::Close, Event::Enter] {
        assert_eq!(w.dispatch(e), Err(Error::Closed));
    }
    assert_eq!(w.value(Id(1)), Ok(&Value::Text("before".into())));
}
#[test]
fn enforces_utf8_byte_limits_before_edits_and_joined_output() {
    let mut w = greeter();
    let on_limit = "é".repeat(MAX_TEXT_BYTES / 2);
    w.dispatch(Event::Edit(Id(1), &on_limit)).unwrap();
    assert_eq!(
        w.dispatch(Event::Edit(Id(1), &(on_limit.clone() + "x"))),
        Err(Error::TextTooLong)
    );
    assert_eq!(w.value(Id(1)), Ok(&Value::Text(on_limit)));
    assert_eq!(w.dispatch(Event::Activate(Id(3))), Err(Error::TextTooLong));
    assert_eq!(w.value(Id(2)), Ok(&Value::Text(String::new())));
}
#[test]
fn empty_and_full_windows_have_bounded_focus_walks() {
    let mut empty = Window::new(&[]).unwrap();
    empty.dispatch(Event::Tab).unwrap();
    assert_eq!(empty.focus(), None);
    let mut specs: Vec<_> = (0..MAX_CONTROLS)
        .map(|n| spec(n as u8, "Result", Kind::TextOutput))
        .collect();
    let mut full = Window::new(&specs).unwrap();
    full.dispatch(Event::Tab).unwrap();
    assert_eq!(full.focus(), None);
    specs.push(spec(200, "Extra", Kind::TextBox));
    assert!(matches!(Window::new(&specs), Err(Error::TooManyControls)));
}

#[test]
fn convert_action_validates_kinds_and_computes_exact_decimals() {
    let bad = [
        spec(1, "Name", Kind::TextBox),
        spec(
            2,
            "Convert",
            Kind::Button(Action::Convert {
                input: Id(1),
                output: Id(3),
                conversion: UnitConversion::KmToMiles,
            }),
        ),
        spec(3, "Out", Kind::NumberOutput),
    ];
    assert_eq!(Window::new(&bad).err(), Some(Error::WrongKind(Id(1))));

    let specs = [
        spec(1, "Value", Kind::NumberBox),
        spec(
            2,
            "km to mi",
            Kind::Button(Action::Convert {
                input: Id(1),
                output: Id(6),
                conversion: UnitConversion::KmToMiles,
            }),
        ),
        spec(
            3,
            "mi to km",
            Kind::Button(Action::Convert {
                input: Id(1),
                output: Id(6),
                conversion: UnitConversion::MilesToKm,
            }),
        ),
        spec(
            4,
            "C to F",
            Kind::Button(Action::Convert {
                input: Id(1),
                output: Id(6),
                conversion: UnitConversion::CelsiusToFahrenheit,
            }),
        ),
        spec(
            5,
            "F to C",
            Kind::Button(Action::Convert {
                input: Id(1),
                output: Id(6),
                conversion: UnitConversion::FahrenheitToCelsius,
            }),
        ),
        spec(6, "Converted", Kind::NumberOutput),
    ];
    let mut w = Window::new(&specs).unwrap();
    w.dispatch(Event::Edit(Id(1), "12")).unwrap();
    w.dispatch(Event::Activate(Id(2))).unwrap();
    assert_eq!(
        w.value(Id(6)),
        Ok(&Value::Number(
            vilok::decimal::Decimal::parse("7.46").unwrap()
        ))
    );
    w.dispatch(Event::Edit(Id(1), "1")).unwrap();
    w.dispatch(Event::Activate(Id(3))).unwrap();
    assert_eq!(
        w.value(Id(6)),
        Ok(&Value::Number(
            vilok::decimal::Decimal::parse("1.61").unwrap()
        ))
    );
    w.dispatch(Event::Edit(Id(1), "20")).unwrap();
    w.dispatch(Event::Activate(Id(4))).unwrap();
    assert_eq!(
        w.value(Id(6)),
        Ok(&Value::Number(vilok::decimal::Decimal::from(68i64)))
    );
    w.dispatch(Event::Edit(Id(1), "70")).unwrap();
    w.dispatch(Event::Activate(Id(5))).unwrap();
    assert_eq!(
        w.value(Id(6)),
        Ok(&Value::Number(
            vilok::decimal::Decimal::parse("21.11").unwrap()
        ))
    );
}
