#![forbid(unsafe_code)]

#[path = "../src/gui_layout_prototype.rs"]
mod gui_layout_prototype;
#[path = "../src/window_prototype.rs"]
pub mod window_prototype;
use gui_layout_prototype::*;
use window_prototype::{Event, Id, Kind, Spec, Value};

#[test]
fn wide_and_narrow_frames_match() {
    let scene = calculator();
    let wide = scene.frame(401).unwrap();
    assert_eq!(
        wide.cells[0].rect,
        Rect {
            x: 0,
            y: 0,
            width: 195,
            height: 56
        }
    );
    assert_eq!(
        wide.cells[1].rect,
        Rect {
            x: 207,
            y: 0,
            width: 194,
            height: 56
        }
    );
    assert_eq!(wide.height, 192);
    let narrow = scene.frame(144).unwrap();
    assert_eq!(narrow.height, 328);
    for (i, c) in narrow.cells.iter().enumerate() {
        assert_eq!(c.id, Id(i as u8 + 1));
        assert_eq!(c.rect.y as usize, i * 68);
        assert_eq!(c.rect.width, 144);
    }
    assert!(matches!(scene.frame(143), Err(LayoutError::TooSmall)));
    assert!(matches!(
        scene.frame(MAX_EXTENT + 1),
        Err(LayoutError::InvalidExtent)
    ));
}
#[test]
fn layout_rejects_missing_repeated_reordered_or_empty_groups() {
    let specs = [
        Spec {
            id: Id(1),
            label: "x",
            kind: Kind::TextBox,
        },
        Spec {
            id: Id(2),
            label: "y",
            kind: Kind::TextOutput,
        },
    ];
    for rows in [&[&[Id(1)][..]][..], &[&[Id(2), Id(1)]], &[&[Id(1), Id(1)]]] {
        assert!(matches!(
            Scene::new(&specs, rows, 0),
            Err(LayoutError::ControlOrder)
        ));
    }
    assert!(matches!(
        Scene::new(&specs, &[&[]], 0),
        Err(LayoutError::EmptyRow)
    ));
    assert!(matches!(
        Scene::new(&specs, &[], 65),
        Err(LayoutError::InvalidExtent)
    ));
}
#[test]
fn frame_is_bounded_without_mutating_calculation() {
    let mut scene = calculator();
    let w = &mut scene.window;
    w.dispatch(Event::Edit(Id(1), "0.1")).unwrap();
    w.dispatch(Event::Edit(Id(2), "0.2")).unwrap();
    w.dispatch(Event::Activate(Id(3))).unwrap();
    for width in 144..=MAX_EXTENT {
        let f = scene.frame(width).unwrap();
        assert_eq!(f.cells.len(), 5);
        for cell in f.cells {
            assert!(cell.rect.x + cell.rect.width <= width);
            assert!(cell.rect.y + cell.rect.height <= f.height);
        }
    }
    let Value::Number(n) = scene.window.value(Id(5)).unwrap() else {
        panic!("output should be numeric")
    };
    assert_eq!(n.to_string(), "0.3");
}

#[test]
fn alternate_scene_uses_shared_state_and_its_own_spacing() {
    let mut scene = greeter();
    assert_eq!(scene.gap(), 8);
    assert_eq!(scene.specs().len(), 3);
    assert_eq!(scene.frame(160).unwrap().height, 184);
    scene.window.dispatch(Event::Edit(Id(1), "Rima")).unwrap();
    scene.window.dispatch(Event::Activate(Id(2))).unwrap();
    assert_eq!(
        scene.window.value(Id(3)),
        Ok(&Value::Text("Hello, Rima".into()))
    );
}

#[test]
fn unit_converter_exact_conversions_and_error_recovery() {
    let mut scene = unit_converter();
    assert_eq!(scene.gap(), DEFAULT_GAP);
    assert_eq!(scene.specs().len(), 6);

    // Matches examples/unit-converter.vilok: 12 km -> 7.456452 mi (rounds to 7.46)
    scene.window.dispatch(Event::Edit(Id(1), "12")).unwrap();
    scene.window.dispatch(Event::Activate(Id(2))).unwrap();
    let Value::Number(miles) = scene.window.value(Id(6)).unwrap() else {
        panic!("output should be numeric")
    };
    assert_eq!(miles.to_string(), "7.456452");
    assert_eq!(miles.round_to(2).unwrap().to_string(), "7.46");

    // Exact international mile: 10 mi -> 16.09344 km
    scene.window.dispatch(Event::Edit(Id(1), "10")).unwrap();
    scene.window.dispatch(Event::Activate(Id(3))).unwrap();
    assert_eq!(
        scene.window.value(Id(6)),
        Ok(&Value::Number(
            vilok::decimal::Decimal::parse("16.09344").unwrap()
        ))
    );

    // Matches examples/unit-converter.vilok: 20 C -> 68 F, and inverse 68 F -> 20 C
    scene.window.dispatch(Event::Edit(Id(1), "20")).unwrap();
    scene.window.dispatch(Event::Activate(Id(4))).unwrap();
    assert_eq!(
        scene.window.value(Id(6)),
        Ok(&Value::Number(vilok::decimal::Decimal::from(68i64)))
    );

    scene.window.dispatch(Event::Edit(Id(1), "68")).unwrap();
    scene.window.dispatch(Event::Activate(Id(5))).unwrap();
    assert_eq!(
        scene.window.value(Id(6)),
        Ok(&Value::Number(vilok::decimal::Decimal::from(20i64)))
    );

    // Fixed point: -40 C == -40 F in both directions
    scene.window.dispatch(Event::Edit(Id(1), "-40")).unwrap();
    scene.window.dispatch(Event::Activate(Id(4))).unwrap();
    assert_eq!(
        scene.window.value(Id(6)),
        Ok(&Value::Number(vilok::decimal::Decimal::from(-40i64)))
    );
    scene.window.dispatch(Event::Activate(Id(5))).unwrap();
    assert_eq!(
        scene.window.value(Id(6)),
        Ok(&Value::Number(vilok::decimal::Decimal::from(-40i64)))
    );

    // Invalid input reports the Value field and preserves the previous converted output
    scene.window.dispatch(Event::Edit(Id(1), "oops")).unwrap();
    assert_eq!(
        scene.window.dispatch(Event::Activate(Id(2))),
        Err(window_prototype::Error::InvalidNumber(Id(1)))
    );
    assert_eq!(
        scene.window.value(Id(6)),
        Ok(&Value::Number(vilok::decimal::Decimal::from(-40i64)))
    );

    // Overflow preserves the previous converted output
    scene
        .window
        .dispatch(Event::Edit(Id(1), "9223372036854775807"))
        .unwrap();
    assert_eq!(
        scene.window.dispatch(Event::Activate(Id(3))),
        Err(window_prototype::Error::Arithmetic)
    );
    assert_eq!(
        scene.window.value(Id(6)),
        Ok(&Value::Number(vilok::decimal::Decimal::from(-40i64)))
    );
}

#[test]
fn unit_converter_layout_and_keyboard_order_are_bounded() {
    let mut scene = unit_converter();
    let wide = scene.frame(401).unwrap();
    assert_eq!(wide.cells.len(), 6);
    assert_eq!(wide.height, 260);
    // Row 2 buttons sit side-by-side at wide width
    assert_eq!(wide.cells[1].rect.y, wide.cells[2].rect.y);
    // Row 3 buttons sit side-by-side at wide width
    assert_eq!(wide.cells[3].rect.y, wide.cells[4].rect.y);

    // At narrow width 144, every control wraps into a single column in declaration order
    let narrow = scene.frame(144).unwrap();
    assert_eq!(narrow.height, 396);
    for (i, c) in narrow.cells.iter().enumerate() {
        assert_eq!(c.id, Id(i as u8 + 1));
        assert_eq!(c.rect.y as usize, i * 68);
        assert_eq!(c.rect.width, 144);
    }
    assert!(matches!(scene.frame(143), Err(LayoutError::TooSmall)));

    for width in 144..=MAX_EXTENT {
        let f = scene.frame(width).unwrap();
        assert_eq!(f.cells.len(), 6);
        for cell in f.cells {
            assert!(cell.rect.x + cell.rect.width <= width);
            assert!(cell.rect.y + cell.rect.height <= f.height);
        }
    }

    // Keyboard Tab order visits Value -> 4 buttons -> wraps to Value (skipping output)
    assert_eq!(scene.window.focus(), Some(Id(1)));
    scene.window.dispatch(Event::Edit(Id(1), "0")).unwrap();
    scene.window.dispatch(Event::Tab).unwrap();
    assert_eq!(scene.window.focus(), Some(Id(2)));
    scene.window.dispatch(Event::Tab).unwrap();
    assert_eq!(scene.window.focus(), Some(Id(3)));
    scene.window.dispatch(Event::Tab).unwrap();
    assert_eq!(scene.window.focus(), Some(Id(4)));
    scene.window.dispatch(Event::Enter).unwrap();
    assert_eq!(
        scene.window.value(Id(6)),
        Ok(&Value::Number(vilok::decimal::Decimal::from(32i64)))
    );
    scene.window.dispatch(Event::Tab).unwrap();
    assert_eq!(scene.window.focus(), Some(Id(5)));
    scene.window.dispatch(Event::Tab).unwrap();
    assert_eq!(scene.window.focus(), Some(Id(1)));
}

#[test]
fn unit_converter_matches_vilok_example_program_output() {
    let source = include_str!("../examples/unit-converter.vilok");
    let program = vilok::engine::check(source).expect("examples/unit-converter.vilok checks");
    let mut input = std::io::Cursor::new(Vec::<u8>::new());
    let mut out = Vec::new();
    program
        .run(&mut input, &mut out)
        .expect("examples/unit-converter.vilok runs");
    let rendered = String::from_utf8(out).expect("utf-8 output");
    let lines: Vec<&str> = rendered.lines().collect();
    assert_eq!(lines, vec!["7.46", "68"]);

    let mut scene = unit_converter();
    scene.window.dispatch(Event::Edit(Id(1), "12")).unwrap();
    scene.window.dispatch(Event::Activate(Id(2))).unwrap();
    let Value::Number(miles) = scene.window.value(Id(6)).unwrap() else {
        panic!("output should be numeric")
    };
    assert_eq!(miles.round_to(2).unwrap().to_string(), lines[0]);

    scene.window.dispatch(Event::Edit(Id(1), "20")).unwrap();
    scene.window.dispatch(Event::Activate(Id(4))).unwrap();
    let Value::Number(fahrenheit) = scene.window.value(Id(6)).unwrap() else {
        panic!("output should be numeric")
    };
    assert_eq!(fahrenheit.to_string(), lines[1]);
}
