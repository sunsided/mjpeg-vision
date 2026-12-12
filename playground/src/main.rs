//! Interactive view of what Motion JPEG coefficients reveal about a scene.
//!
//! ```mermaid
//! graph LR
//!     video[Video file] -- ffmpeg --> source[source: MJPEG clip in memory]
//!     source --> survey[analysis: survey of all frames]
//!     source --> player[analysis: observer at the shown frame]
//!     survey --> plots
//!     player --> view
//!     player --> inspector
//! ```
#![forbid(unsafe_code)]

mod analysis;
mod app;
mod convert;
mod overlay;
mod quality;
mod source;

use std::env;
use std::path::PathBuf;

use eframe::egui;

/// Opens the window. The optional first argument is the video to load.
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1440.0, 960.0]),
        ..Default::default()
    };
    let video = env::args_os().nth(1).map(PathBuf::from);

    eframe::run_native(
        "MJPEG vision playground",
        options,
        Box::new(|context| Ok(Box::new(app::App::new(&context.egui_ctx, video)))),
    )
}
