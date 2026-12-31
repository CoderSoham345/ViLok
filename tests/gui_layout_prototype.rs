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
