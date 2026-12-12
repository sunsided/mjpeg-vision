//! A Motion JPEG camera up to the quantizer. Entropy coding is lossless and would change
//! nothing here.

use std::f32::consts::{FRAC_1_SQRT_2, PI};
use std::sync::LazyLock;

use eframe::egui::{Color32, ColorImage};
use mjpeg_vision::{Block, Component, dct};

use crate::convert::channel;
use crate::pond::{Color, HEIGHT, Picture, WIDTH};
use crate::quality;

/// The transform as a matrix: `BASIS[u][x]` is the cosine of frequency `u` at sample `x`.
static BASIS: LazyLock<[[f32; 8]; 8]> = LazyLock::new(|| {
    let cosine = |u: u8, x: u8| (f32::from((2 * x + 1) * u) * PI / 16.0).cos();
    let row = |u: u8| {
        let scale = if u == 0 { 0.5 * FRAC_1_SQRT_2 } else { 0.5 };
        [0, 1, 2, 3, 4, 5, 6, 7].map(|x| scale * cosine(u, x))
    };

    [0, 1, 2, 3, 4, 5, 6, 7].map(row)
});

/// A compressed frame.
pub struct Shot {
    /// Brightness at full resolution.
    pub luma: Component,
    /// Blue and red difference at half of the resolution.
    chroma: [Component; 2],
}

impl Shot {
    /// Compresses a picture with a quality from 1 to 100.
    pub fn take(picture: &Picture, quality: u16) -> Self {
        let chroma = |weights: Color| {
            let table = quality::chroma(quality);
            encode(WIDTH / 2, HEIGHT / 2, table, |x, y| {
                weigh(average(picture, x, y), weights)
            })
        };

        Self {
            luma: encode(WIDTH, HEIGHT, quality::luma(quality), |x, y| {
                weigh(picture[y * WIDTH + x], [0.299, 0.587, 0.114]) - 128.0
            }),
            chroma: [
                chroma([-0.168_736, -0.331_264, 0.5]),
                chroma([0.5, -0.418_688, -0.081_312]),
            ],
        }
    }

    /// Reconstructs the picture as a viewer would see it.
    pub fn develop(&self) -> ColorImage {
        let luma = dct::plane(&self.luma);
        let [blue, red] = self.chroma.each_ref().map(dct::plane);
        let pixels = luma.iter().enumerate().map(|(index, &luma)| {
            let half = index / WIDTH / 2 * (WIDTH / 2) + index % WIDTH / 2;
            color(luma, blue[half], red[half])
        });

        ColorImage::new([WIDTH, HEIGHT], pixels.collect())
    }
}

/// Sum of the weighted channels of a colour in grey levels.
fn weigh(color: Color, weights: Color) -> f32 {
    let channels = color.iter().zip(weights);

    255.0
        * channels
            .map(|(value, weight)| value.clamp(0.0, 1.0) * weight)
            .sum::<f32>()
}

/// Mean colour of the 2×2 pixels that share a chroma sample.
fn average(picture: &Picture, x: usize, y: usize) -> Color {
    let first = 2 * y * WIDTH + 2 * x;
    let pixels = [first, first + 1, first + WIDTH, first + WIDTH + 1].map(|index| picture[index]);

    std::array::from_fn(|channel| pixels.iter().map(|pixel| pixel[channel]).sum::<f32>() / 4.0)
}

/// Transforms and quantizes a plane. `sample` returns values centred on zero.
fn encode(
    width: usize,
    height: usize,
    table: [u16; 64],
    sample: impl Fn(usize, usize) -> f32,
) -> Component {
    let blocks_wide = width / 8;
    let blocks = (0..blocks_wide * (height / 8)).map(|index| {
        let (left, top) = (8 * (index % blocks_wide), 8 * (index / blocks_wide));
        let samples = std::array::from_fn(|y| std::array::from_fn(|x| sample(left + x, top + y)));
        quantize(&transform(&samples), &table)
    });

    Component::new(blocks_wide, table, blocks.collect()).expect("the size is a multiple of 8")
}

/// Forward cosine transform: rows first, then columns.
fn transform(samples: &[[f32; 8]; 8]) -> [f32; 64] {
    let dot = |a: &[f32; 8], b: &[f32; 8]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
    // Transposed: one entry per horizontal frequency with all eight rows.
    let rows: [[f32; 8]; 8] = BASIS.map(|basis| samples.map(|row| dot(&basis, &row)));

    std::array::from_fn(|index| dot(&BASIS[index / 8], &rows[index % 8]))
}

/// Rounds the coefficients to multiples of their steps.
#[expect(
    clippy::cast_possible_truncation,
    reason = "coefficients of 8-bit samples stay below 2048"
)]
fn quantize(coefficients: &[f32; 64], table: &[u16; 64]) -> Block {
    std::array::from_fn(|index| {
        (coefficients[index] / f32::from(table[index])).round_ties_even() as i16
    })
}

/// Converts full range `YCbCr` (JFIF) to a colour.
fn color(luma: u8, blue: u8, red: u8) -> Color32 {
    let (luma, blue, red) = (
        f32::from(luma),
        f32::from(blue) - 128.0,
        f32::from(red) - 128.0,
    );
    let [red, green, blue] = [
        luma + 1.402 * red,
        luma - 0.344_136 * blue - 0.714_136 * red,
        luma + 1.772 * blue,
    ]
    .map(|level| channel(level / 255.0));

    Color32::from_rgb(red, green, blue)
}
