#![cfg(target_arch = "wasm32")]

mod dom;
#[cfg(feature = "gui-preview")]
#[path = "../../src/gui_layout_prototype.rs"]
pub mod gui_layout_prototype;
#[cfg(feature = "gui-preview")]
mod gui_preview;
mod ingress;
mod playground;
mod site;
#[cfg(feature = "gui-preview")]
#[path = "../../src/window_prototype.rs"]
pub mod window_prototype;
mod worker;

use wasm_bindgen::{JsCast, prelude::*};

#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    match js_sys::global().dyn_into::<web_sys::DedicatedWorkerGlobalScope>() {
        Ok(g) => worker::start(g),
        Err(_) => {
            let document = dom::document();
            #[cfg(feature = "gui-preview")]
            if document.get_element_by_id("gui-proof").is_some() {
                gui_preview::start();
                return Ok(());
            }
            if document.get_element_by_id("workspace").is_some() {
                playground::start();
            } else {
                site::start();
            }
            Ok(())
        }
    }
}
