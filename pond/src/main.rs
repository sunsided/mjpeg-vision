//! A koi pond, seen by a camera and by its JPEG coefficients.
//!
//! The left side shows the pond after JPEG compression. The right side is drawn from the
//! analysis of the same coefficients: a stroke per block along its strongest edge, warm
//! where the block provably moved. Drag the line between them.
//!
//! ```mermaid
//! graph LR
//!     pond[pond: paint a frame] --> camera[camera: quantize blocks]
//!     camera --> photo[decoded photo]
//!     camera --> sketch[sketch: change, motion, edges]
//! ```
#![forbid(unsafe_code)]

mod camera;
#[path = "../../playground/src/convert.rs"]
#[expect(dead_code, reason = "shared with the playground, which uses all of it")]
mod convert;
mod koi;
mod pond;
#[path = "../../playground/src/quality.rs"]
mod quality;
mod sketch;
mod stage;
mod studio;
mod window;

#[cfg(not(target_arch = "wasm32"))]
use eframe::egui;

/// Opens the window.
#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([360.0, 360.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Koi, from JPEG coefficients",
        options,
        Box::new(|context| Ok(Box::new(window::Window::new(&context.egui_ctx)))),
    )
}

/// Takes over the canvas of the web page and removes the loading message.
#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;

    let document = web_sys::window()
        .and_then(|window| window.document())
        .expect("runs in a web page");
    let canvas = document
        .get_element_by_id("pond")
        .and_then(|element| element.dyn_into().ok())
        .expect("index.html has a canvas with this identifier");

    wasm_bindgen_futures::spawn_local(async move {
        let started = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|context| Ok(Box::new(window::Window::new(&context.egui_ctx)))),
            )
            .await;

        if let Some(message) = document.get_element_by_id("message") {
            match started {
                Ok(()) => message.remove(),
                Err(_) => message.set_text_content(Some("This demo needs a browser with WebGL.")),
            }
        }
    });
}
