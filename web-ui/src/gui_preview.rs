//! Interactive host only for the explicit GUI proof build (not language syntax).
use crate::{
    dom,
    gui_layout_prototype::{MAX_EXTENT, Scene, calculator, greeter, unit_converter},
    window_prototype::{Error, Event, Id, Kind, Value},
};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{HtmlElement, HtmlInputElement};

fn key(id: Id) -> String {
    format!("gui-{}", id.0)
}
fn report(scene: &Scene<'_>, error: &Error) -> String {
    match error {
        Error::InvalidNumber(id) => format!(
            "{}: enter a number.",
            scene.window.label(*id).unwrap_or("Input")
        ),
        Error::TextTooLong => "Input is too long.".into(),
        Error::Arithmetic => "That result is outside the supported decimal range.".into(),
        _ => "This control could not complete the action.".into(),
    }
}
fn reflow(scene: &Scene<'_>, root: &HtmlElement) {
    let width = root.client_width().clamp(144, i32::from(MAX_EXTENT)) as u16;
    let Ok(frame) = scene.frame(width) else {
        return;
    };
    let _ = root
        .style()
        .set_property("row-gap", &format!("{}px", scene.gap()));
    for cell in frame.cells {
        let el = dom::get(&format!("slot-{}", cell.id.0));
        let style = el.style();
        // In-flow grid rows grow to fit zoomed text. Layout owns wrapping;
        // native labels and controls, not pixels on a canvas, own semantics.
        let _ = style.set_property(
            "grid-row",
            &(1 + cell.rect.y / (crate::gui_layout_prototype::CONTROL_HEIGHT + scene.gap()))
                .to_string(),
        );
        let _ = style.set_property("margin-inline-start", &format!("{}px", cell.rect.x));
        let _ = style.set_property("width", &format!("{}px", cell.rect.width));
    }
}
fn update(scene: &Scene<'_>) {
    for spec in scene.specs() {
        let id = key(spec.id);
        match scene.window.value(spec.id) {
            Ok(Value::Number(n)) => dom::text(&id, &n.to_string()),
            Ok(Value::Text(s)) if matches!(spec.kind, Kind::TextOutput) => dom::text(&id, s),
            Ok(Value::NumberInput { parsed, .. }) => dom::attr(
                &dom::get(&id),
                "aria-invalid",
                if parsed.is_none() { "true" } else { "false" },
            ),
            _ => {}
        }
    }
}
pub fn start() {
    match dom::params().get("example").as_deref() {
        Some("greeting") => {
            dom::text("demo-name", "Greeter");
            dom::document().set_title("Greeter · ViLok GUI preview");
            dom::text("demo-intro", "Enter your name, then choose Say hello.");
            mount(greeter(), dom::get("gui-proof"));
        }
        Some("converter") => {
            dom::text("demo-name", "Unit converter");
            dom::document().set_title("Unit converter · ViLok GUI preview");
            dom::text(
                "demo-intro",
                "Enter a value, then choose a unit conversion.",
            );
            mount(unit_converter(), dom::get("gui-proof"));
        }
        _ => {
            mount(calculator(), dom::get("gui-proof"));
        }
    }
}
fn mount(scene: Scene<'static>, root: HtmlElement) {
    let scene = Rc::new(RefCell::new(scene));
    for spec in scene.borrow().specs() {
        let id = spec.id;
        let key = key(id);
        let slot = dom::element("div", "slot", "");
        slot.set_id(&format!("slot-{}", id.0));
        let tag = match spec.kind {
            Kind::Button(_) => "button",
            Kind::TextBox | Kind::NumberBox => "input",
            _ => "output",
        };
        let control = dom::element(tag, "", "");
        control.set_id(&key);
        if tag == "button" {
            control.set_text_content(Some(spec.label));
            dom::attr(&control, "type", "button");
            let scene = scene.clone();
            dom::event(&control, "click", move |_| {
                let mut model = scene.borrow_mut();
                let result = model.window.dispatch(Event::Activate(id));
                dom::text(
                    "gui-status",
                    &result.err().map(|e| report(&model, &e)).unwrap_or_default(),
                );
                update(&model);
            });
        } else {
            let label = dom::element("label", "", spec.label);
            dom::attr(&label, "for", &key);
            dom::append(&slot, &label);
            if tag == "input" {
                let input = control.clone().unchecked_into::<HtmlInputElement>();
                let init = if matches!(spec.kind, Kind::NumberBox) {
                    dom::attr(&input, "inputmode", "decimal");
                    "0"
                } else {
                    ""
                };
                input.set_value(init);
                // Worst case UTF-8 per UTF-16 unit is three bytes. Clamp before
                // crossing the host boundary, independently of HTML maxlength.
                input.set_max_length(170);
                dom::attr(&input, "aria-describedby", "gui-status");
                let scene = scene.clone();
                dom::event(&control, "input", move |_| {
                    let raw = js_sys::Reflect::get(&input, &JsValue::from_str("value"))
                        .ok()
                        .and_then(|v| v.dyn_into::<js_sys::JsString>().ok());
                    let mut model = scene.borrow_mut();
                    let Some(raw) = raw.filter(|s| s.length() <= 170) else {
                        // Revert DOM edits the model did not accept; never calculate on stale hidden state.
                        match model.window.value(id) {
                            Ok(Value::NumberInput { draft, .. }) | Ok(Value::Text(draft)) => {
                                input.set_value(draft)
                            }
                            _ => {}
                        }
                        dom::text("gui-status", "Input is too long.");
                        return;
                    };
                    if let Err(e) = model.window.dispatch(Event::Edit(id, &String::from(raw))) {
                        dom::text("gui-status", &report(&model, &e));
                    } else {
                        dom::text("gui-status", "");
                    }
                    update(&model);
                });
            }
        }
        dom::append(&slot, &control);
        dom::append(&root, &slot);
    }
    update(&scene.borrow());
    reflow(&scene.borrow(), &root);
    let scene = scene.clone();
    dom::event(&dom::window(), "resize", move |_| {
        reflow(&scene.borrow(), &root)
    });
    dom::text("engineStatus", "Interactive preview ready");
}
