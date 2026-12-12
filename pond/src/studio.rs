//! Paints, compresses and analyses frames, so that drawing stays smooth meanwhile: on a thread
//! of its own, or in small portions in a browser, where threads are not available.

use eframe::egui::ColorImage;

use crate::sketch::Findings;

#[cfg(target_arch = "wasm32")]
#[path = "studio/portions.rs"]
mod implementation;
#[cfg(not(target_arch = "wasm32"))]
#[path = "studio/thread.rs"]
mod implementation;

pub use implementation::Studio;

/// Settings of the camera.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    /// Quality on the scale of libjpeg, 1 to 100.
    pub quality: u16,
    /// Standard deviation of the sensor noise in grey levels.
    pub noise: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            quality: 60,
            noise: 1.0,
        }
    }
}

/// A finished frame.
pub struct Exposure {
    /// The picture after compression.
    pub photo: ColorImage,
    /// What its coefficients reveal.
    pub findings: Findings,
}
