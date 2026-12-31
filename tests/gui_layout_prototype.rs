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
fn calculator_gui_and_cli_parity_including_negatives_and_overflow() {
    let calc_source = include_str!("../examples/calculator-app.vilok");
    let calc_program = vilok::engine::check(calc_source).expect("calculator-app.vilok checks");
    let cases = [
        (1, Id(3), "0.1", "0.2", "0.3"),
        (2, Id(4), "0.1", "0.2", "-0.1"),
        (1, Id(3), "-1.5", "0.5", "-1"),
        (2, Id(4), "-1.5", "-2.25", "0.75"),
    ];
    let mut scene = calculator();
    for (op, button_id, a, b, expected) in cases {
        let mut cli_in = std::io::Cursor::new(format!("{op}\n{a}\n{b}\n").into_bytes());
        let mut cli_out = Vec::new();
        calc_program
            .run(&mut cli_in, &mut cli_out)
            .expect("CLI calculator run succeeds");
        let cli_raw = String::from_utf8(cli_out).unwrap();
        let cli_rendered = cli_raw
            .split("---VILOK-RESULT---")
            .nth(1)
            .unwrap()
            .trim()
            .to_owned();
        assert_eq!(cli_rendered, expected);

        scene.window.dispatch(Event::Edit(Id(1), a)).unwrap();
        scene.window.dispatch(Event::Edit(Id(2), b)).unwrap();
        scene.window.dispatch(Event::Activate(button_id)).unwrap();
        let Value::Number(gui_num) = scene.window.value(Id(5)).unwrap() else {
            panic!("calculator output should be numeric")
        };
        assert_eq!(gui_num.to_string(), cli_rendered);
    }

    // Overflow parity: CLI fails cleanly and GUI preserves previous output (0.75)
    let mut cli_in = std::io::Cursor::new("1\n9223372036854775807\n1\n".as_bytes());
    let mut cli_out = Vec::new();
    assert!(calc_program.run(&mut cli_in, &mut cli_out).is_err());

    scene
        .window
        .dispatch(Event::Edit(Id(1), "9223372036854775807"))
        .unwrap();
    scene.window.dispatch(Event::Edit(Id(2), "1")).unwrap();
    assert_eq!(
        scene.window.dispatch(Event::Activate(Id(3))),
        Err(window_prototype::Error::Arithmetic)
    );
    assert_eq!(
        scene.window.value(Id(5)),
        Ok(&Value::Number(
            vilok::decimal::Decimal::parse("0.75").unwrap()
        ))
    );
}

#[test]
fn unit_converter_exact_conversions_and_error_recovery() {
    let mut scene = unit_converter();
    assert_eq!(scene.gap(), DEFAULT_GAP);
    assert_eq!(scene.specs().len(), 6);

    // Matches examples/unit-converter.vilok & examples/unit-converter-app.vilok: 12 km -> 7.46 mi
    scene.window.dispatch(Event::Edit(Id(1), "12")).unwrap();
    scene.window.dispatch(Event::Activate(Id(2))).unwrap();
    let Value::Number(miles) = scene.window.value(Id(6)).unwrap() else {
        panic!("output should be numeric")
    };
    assert_eq!(miles.to_string(), "7.46");

    // 10 mi -> 16.09 km (rounded to 2 places by unit-converter-app.vilok)
    scene.window.dispatch(Event::Edit(Id(1), "10")).unwrap();
    scene.window.dispatch(Event::Activate(Id(3))).unwrap();
    assert_eq!(
        scene.window.value(Id(6)),
        Ok(&Value::Number(
            vilok::decimal::Decimal::parse("16.09").unwrap()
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
fn unit_converter_gui_and_cli_parity_all_four_directions_negatives_and_overflow() {
    // 1. Original examples/unit-converter.vilok CLI outputs match GUI
    let legacy_source = include_str!("../examples/unit-converter.vilok");
    let legacy_program = vilok::engine::check(legacy_source).expect("legacy example checks");
    let mut legacy_in = std::io::Cursor::new(Vec::<u8>::new());
    let mut legacy_out = Vec::new();
    legacy_program
        .run(&mut legacy_in, &mut legacy_out)
        .expect("legacy example runs");
    let legacy_lines: Vec<String> = String::from_utf8(legacy_out)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(legacy_lines, vec!["7.46", "68"]);

    // 2. Full 4-direction parity (including negatives and decimals) between
    //    CLI execution of examples/unit-converter-app.vilok and GUI scene
    let app_source = include_str!("../examples/unit-converter-app.vilok");
    let app_program = vilok::engine::check(app_source).expect("unit-converter-app.vilok checks");
    let cases = [
        (1, Id(2), "12", "7.46"),
        (1, Id(2), "-5", "-3.11"),
        (2, Id(3), "10", "16.09"),
        (2, Id(3), "-2.5", "-4.02"),
        (3, Id(4), "20", "68"),
        (3, Id(4), "-40", "-40"),
        (4, Id(5), "68", "20"),
        (4, Id(5), "-40", "-40"),
        (4, Id(5), "70", "21.11"),
    ];
    let mut scene = unit_converter();
    for (dir, button_id, raw_value, expected) in cases {
        let mut cli_in = std::io::Cursor::new(format!("{dir}\n{raw_value}\n").into_bytes());
        let mut cli_out = Vec::new();
        app_program
            .run(&mut cli_in, &mut cli_out)
            .expect("CLI run succeeds");
        let cli_raw = String::from_utf8(cli_out).unwrap();
        let cli_rendered = cli_raw
            .split("---VILOK-RESULT---")
            .nth(1)
            .unwrap()
            .trim()
            .to_owned();
        assert_eq!(
            cli_rendered, expected,
            "CLI mismatch for dir={dir} val={raw_value}"
        );

        scene
            .window
            .dispatch(Event::Edit(Id(1), raw_value))
            .unwrap();
        scene.window.dispatch(Event::Activate(button_id)).unwrap();
        let Value::Number(gui_num) = scene.window.value(Id(6)).unwrap() else {
            panic!("output should be numeric")
        };
        assert_eq!(
            gui_num.to_string(),
            cli_rendered,
            "GUI vs CLI mismatch for dir={dir} val={raw_value}"
        );
    }

    // 3. Overflow parity across overflowing directions: CLI errors cleanly and GUI
    //    returns Error::Arithmetic while preserving the last valid output (21.11)
    let overflow_input = "9223372036854775807";
    for (dir, button_id) in [(2, Id(3)), (3, Id(4)), (4, Id(5))] {
        let mut cli_in = std::io::Cursor::new(format!("{dir}\n{overflow_input}\n").into_bytes());
        let mut cli_out = Vec::new();
        assert!(
            app_program.run(&mut cli_in, &mut cli_out).is_err(),
            "CLI should fail on overflow for dir={dir}"
        );
        scene
            .window
            .dispatch(Event::Edit(Id(1), overflow_input))
            .unwrap();
        assert_eq!(
            scene.window.dispatch(Event::Activate(button_id)),
            Err(window_prototype::Error::Arithmetic),
            "GUI should return Arithmetic error on overflow for dir={dir}"
        );
        assert_eq!(
            scene.window.value(Id(6)),
            Ok(&Value::Number(
                vilok::decimal::Decimal::parse("21.11").unwrap()
            ))
        );
    }
}
