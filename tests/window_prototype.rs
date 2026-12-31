#![forbid(unsafe_code)]

#[path = "../src/window_prototype.rs"]
mod window_prototype;

use vilok::decimal::Decimal;
use window_prototype::{
    Action, Error, Event, Id, Kind, MAX_CONTROLS, MAX_TEXT_BYTES, Spec, Value, Window,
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
fn run_vilok_bridge_validates_source_kinds_and_supports_numeric_and_text_apps() {
    static ONE_INPUT: [Id; 1] = [Id(1)];
    static TWO_INPUTS: [Id; 2] = [Id(1), Id(2)];
    static TOO_MANY: [Id; 9] = [
        Id(1),
        Id(1),
        Id(1),
        Id(1),
        Id(1),
        Id(1),
        Id(1),
        Id(1),
        Id(1),
    ];

    // 1. Invalid ViLok syntax is rejected upfront when building the window
    let bad_source = [
        spec(1, "Value", Kind::NumberBox),
        spec(
            2,
            "Run",
            Kind::Button(Action::RunVilok {
                source: "this is not valid vilok syntax !!!",
                mode: None,
                inputs: &ONE_INPUT,
                output: Id(3),
            }),
        ),
        spec(3, "Out", Kind::NumberOutput),
    ];
    assert_eq!(Window::new(&bad_source).err(), Some(Error::InvalidProgram));

    // 2. Exceeding MAX_BINDING_INPUTS is rejected upfront
    let too_many_inputs = [
        spec(1, "Value", Kind::NumberBox),
        spec(
            2,
            "Run",
            Kind::Button(Action::RunVilok {
                source: "show 1\n",
                mode: None,
                inputs: &TOO_MANY,
                output: Id(3),
            }),
        ),
        spec(3, "Out", Kind::NumberOutput),
    ];
    assert_eq!(
        Window::new(&too_many_inputs).err(),
        Some(Error::InvalidProgram)
    );

    // 3. Wrong output kind is rejected upfront
    let bad_output = [
        spec(1, "Value", Kind::NumberBox),
        spec(
            2,
            "Run",
            Kind::Button(Action::RunVilok {
                source: "show 1\n",
                mode: None,
                inputs: &ONE_INPUT,
                output: Id(1),
            }),
        ),
    ];
    assert_eq!(
        Window::new(&bad_output).err(),
        Some(Error::WrongKind(Id(1)))
    );

    // 4. Reusable numeric bridge runs calculator-app.vilok with two inputs
    const CALC_SRC: &str = include_str!("../examples/calculator-app.vilok");
    let calc_specs = [
        spec(1, "First", Kind::NumberBox),
        spec(2, "Second", Kind::NumberBox),
        spec(
            3,
            "Add",
            Kind::Button(Action::RunVilok {
                source: CALC_SRC,
                mode: Some("1"),
                inputs: &TWO_INPUTS,
                output: Id(4),
            }),
        ),
        spec(4, "Result", Kind::NumberOutput),
    ];
    let mut calc = Window::new(&calc_specs).unwrap();
    calc.dispatch(Event::Edit(Id(1), "0.1")).unwrap();
    calc.dispatch(Event::Edit(Id(2), "0.2")).unwrap();
    calc.dispatch(Event::Activate(Id(3))).unwrap();
    assert_eq!(
        calc.value(Id(4)),
        Ok(&Value::Number(Decimal::parse("0.3").unwrap()))
    );

    // 5. Reusable text bridge preserves colons, leading/trailing whitespace, and empty text verbatim
    const ECHO_TEXT_SRC: &str = "ask for text as entry\nshow \"---VILOK-RESULT---\"\nshow entry\n";
    let text_specs = [
        spec(1, "Note", Kind::TextBox),
        spec(
            2,
            "Save",
            Kind::Button(Action::RunVilok {
                source: ECHO_TEXT_SRC,
                mode: None,
                inputs: &ONE_INPUT,
                output: Id(3),
            }),
        ),
        spec(3, "Output", Kind::TextOutput),
    ];
    let mut text_win = Window::new(&text_specs).unwrap();
    for sample in [
        "Meeting: 10:30",
        "  Meeting: 10:30  ",
        "   leading and trailing   ",
        "",
        "prefix: middle: suffix",
        "---VILOK-RESULT---",
        "before ---VILOK-RESULT--- after",
    ] {
        text_win.dispatch(Event::Edit(Id(1), sample)).unwrap();
        text_win.dispatch(Event::Activate(Id(2))).unwrap();
        assert_eq!(
            text_win.value(Id(3)),
            Ok(&Value::Text(sample.to_owned())),
            "exact text must survive unchanged for {sample:?}"
        );
    }

    // 6. Numeric output validates the entire payload after the result boundary
    //    (never accepting arbitrary trailing numeric tokens) and preserves prior output on error
    const GOOD_NUM_SRC: &str = "show \"---VILOK-RESULT---\"\nshow 42\n";
    const BAD_TOKEN_SRC: &str = "show \"---VILOK-RESULT---\"\nshow \"approx 99\"\n";
    const MISSING_BOUNDARY_SRC: &str = "show 99\n";
    const MULTILINE_NUM_SRC: &str = "show \"---VILOK-RESULT---\"\nshow 1\nshow 2\n";
    static NO_INPUTS: [Id; 0] = [];
    let strict_specs = [
        spec(
            1,
            "Good",
            Kind::Button(Action::RunVilok {
                source: GOOD_NUM_SRC,
                mode: None,
                inputs: &NO_INPUTS,
                output: Id(5),
            }),
        ),
        spec(
            2,
            "Bad token",
            Kind::Button(Action::RunVilok {
                source: BAD_TOKEN_SRC,
                mode: None,
                inputs: &NO_INPUTS,
                output: Id(5),
            }),
        ),
        spec(
            3,
            "No boundary",
            Kind::Button(Action::RunVilok {
                source: MISSING_BOUNDARY_SRC,
                mode: None,
                inputs: &NO_INPUTS,
                output: Id(5),
            }),
        ),
        spec(
            4,
            "Multiline",
            Kind::Button(Action::RunVilok {
                source: MULTILINE_NUM_SRC,
                mode: None,
                inputs: &NO_INPUTS,
                output: Id(5),
            }),
        ),
        spec(5, "Result", Kind::NumberOutput),
    ];
    let mut strict_win = Window::new(&strict_specs).unwrap();
    strict_win.dispatch(Event::Activate(Id(1))).unwrap();
    assert_eq!(
        strict_win.value(Id(5)),
        Ok(&Value::Number(Decimal::from(42i64)))
    );
    for bad_btn in [Id(2), Id(3), Id(4)] {
        assert_eq!(
            strict_win.dispatch(Event::Activate(bad_btn)),
            Err(Error::Arithmetic),
            "invalid numeric output must fail for {bad_btn:?}"
        );
        assert_eq!(
            strict_win.value(Id(5)),
            Ok(&Value::Number(Decimal::from(42i64))),
            "prior numeric output must be preserved after {bad_btn:?}"
        );
    }
}
