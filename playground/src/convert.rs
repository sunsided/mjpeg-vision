//! Conversions of counts, positions and colours, for drawing and statistics.

use eframe::egui::Color32;

/// Converts a count or pixel coordinate. Exact up to 2^24.
#[expect(
    clippy::cast_precision_loss,
    reason = "counts of blocks, frames and pixels are small"
)]
pub fn float(count: usize) -> f32 {
    count as f32
}

/// Converts a count for plotting. Exact up to 2^53.
#[expect(
    clippy::cast_precision_loss,
    reason = "counts of bytes and frames are small"
)]
pub fn double(count: usize) -> f64 {
    count as f64
}

/// Converts a position to the index of the cell it falls into. Negative values become 0.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "float to integer casts saturate"
)]
pub fn index(position: f64) -> usize {
    position as usize
}

/// Converts a fraction between 0 and 1 to a colour channel.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to the range of u8"
)]
pub fn channel(fraction: f32) -> u8 {
    (fraction.clamp(0.0, 1.0) * 255.0).round_ties_even() as u8
}

/// Converts full range `YCbCr` (JFIF) to a colour.
pub fn color(luma: u8, blue: u8, red: u8) -> Color32 {
    let luma = f32::from(luma);
    let (blue, red) = (f32::from(blue) - 128.0, f32::from(red) - 128.0);
    let level = |value: f32| channel(value / 255.0);

    Color32::from_rgb(
        level(luma + 1.402 * red),
        level(luma - 0.344_136 * blue - 0.714_136 * red),
        level(luma + 1.772 * blue),
    )
}
