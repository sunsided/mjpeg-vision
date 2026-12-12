//! Synthetic scenes, quantized by an independent double precision transform.

use std::f64::consts::{FRAC_1_SQRT_2, PI};

use mjpeg_vision::{Block, Component};

/// Blocks per row and rows of blocks of every scene.
pub const BLOCKS: usize = 10;
/// Pixels per row and rows of pixels of every scene.
pub const SIZE: usize = 8 * BLOCKS;

/// Pixels of a scene in grey levels, row by row.
pub type Pixels = Vec<f64>;

/// Evaluates a brightness function at every pixel.
pub fn render(brightness: impl Fn(f64, f64) -> f64) -> Pixels {
    let pixel = |index: usize| {
        let coordinate = |value| f64::from(u32::try_from(value).expect("a small scene"));
        brightness(coordinate(index % SIZE), coordinate(index / SIZE))
    };

    (0..SIZE * SIZE).map(pixel).collect()
}

/// A texture without repetition inside the search window, between 48 and 208.
pub fn texture(x: f64, y: f64) -> f64 {
    let waves = (0.61 * x + 0.23 * y).sin()
        + (0.17 * x - 0.71 * y).sin()
        + (0.043 * x * x * 0.31 + 0.37 * y).sin()
        + (0.029 * y * y * 0.43 - 0.41 * x).cos();

    128.0 + 20.0 * waves
}

/// A table with the same step for every coefficient.
pub fn uniform_table(step: u16) -> [u16; 64] {
    [step; 64]
}

/// Encodes a scene the way a JPEG encoder does, up to the entropy coding.
pub fn encode(pixels: &Pixels, table: [u16; 64]) -> Component {
    let blocks = (0..BLOCKS * BLOCKS).map(|index| {
        let origin = 8 * (index / BLOCKS) * SIZE + 8 * (index % BLOCKS);
        encode_block(&|x, y| pixels[origin + y * SIZE + x], &table)
    });

    Component::new(BLOCKS, table, blocks.collect()).expect("the grid is complete")
}

/// Transforms and quantizes one block, straight from the definition of the transform.
fn encode_block(pixel: &dyn Fn(usize, usize) -> f64, table: &[u16; 64]) -> Block {
    std::array::from_fn(|index| {
        let (u, v) = (index % 8, index / 8);
        let sum: f64 = (0..64)
            .map(|i| (pixel(i % 8, i / 8) - 128.0) * cosine(i % 8, u) * cosine(i / 8, v))
            .sum();

        rounded(sum / f64::from(table[index]))
    })
}

/// Orthonormal cosine basis: frequency `u` at sample `x`.
fn cosine(x: usize, u: usize) -> f64 {
    let phase = f64::from(u32::try_from((2 * x + 1) * u).expect("at most 105")) * PI / 16.0;

    0.5 * phase.cos() * if u == 0 { FRAC_1_SQRT_2 } else { 1.0 }
}

/// Rounds a coefficient to the nearest integer.
#[expect(
    clippy::cast_possible_truncation,
    reason = "coefficients stay below 2048"
)]
fn rounded(value: f64) -> i16 {
    value.round() as i16
}

/// Root mean square difference of a block between two scenes, in grey levels.
pub fn true_change(a: &Pixels, b: &Pixels, index: usize) -> f64 {
    let origin = 8 * (index / BLOCKS) * SIZE + 8 * (index % BLOCKS);
    let squares = (0..64).map(|i| {
        let position = origin + i / 8 * SIZE + i % 8;
        (a[position] - b[position]).powi(2)
    });

    (squares.sum::<f64>() / 64.0).sqrt()
}
