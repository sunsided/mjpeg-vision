//! From coefficients back to pixels, for the few blocks that need it.
//!
//! JPEG uses the orthonormal 8×8 discrete cosine transform. By Parseval's theorem, the sum of
//! squares of a block is the same in both domains, and the DC coefficient is eight times the
//! mean.

use std::sync::LazyLock;

use crate::{Block, Component};

/// The transform as a matrix: `BASIS[u][x]` is the cosine of frequency `u` at sample `x`.
static BASIS: LazyLock<[[f32; 8]; 8]> = LazyLock::new(|| {
    let angle = |x: u8, u: u8| f32::from((2 * x + 1) * u) * std::f32::consts::PI / 16.0;
    let mut basis = [[0.5 * std::f32::consts::FRAC_1_SQRT_2; 8]; 8];

    for (u, row) in (0..).zip(&mut basis).skip(1) {
        for (x, value) in (0..).zip(row) {
            *value = 0.5 * angle(x, u).cos();
        }
    }

    basis
});

/// Multiplies a block with its quantization steps.
#[must_use]
pub fn dequantize(block: &Block, table: &[u16; 64]) -> [f32; 64] {
    std::array::from_fn(|index| f32::from(block[index]) * f32::from(table[index]))
}

/// Reconstructs the 64 pixels of a block, row by row.
#[must_use]
pub fn pixels(block: &Block, table: &[u16; 64]) -> [u8; 64] {
    let coefficients = dequantize(block, table);
    if block[1..].iter().all(|&value| value == 0) {
        return [level(coefficients[0] / 8.0); 64];
    }

    inverse(&coefficients).map(level)
}

/// Reconstructs a whole component: `8 * blocks_wide` pixels per row, `8 * blocks_high` rows.
#[must_use]
pub fn plane(component: &Component) -> Vec<u8> {
    let stride = 8 * component.blocks_wide();
    let mut plane = vec![0; 64 * component.blocks().len()];

    for (index, block) in component.blocks().iter().enumerate() {
        let x = 8 * (index % component.blocks_wide());
        let y = 8 * (index / component.blocks_wide());
        write(
            &mut plane,
            stride,
            (x, y),
            &pixels(block, component.table()),
        );
    }

    plane
}

/// Copies a block of pixels to `(x, y)` in a plane with `stride` pixels per row.
pub(crate) fn write(plane: &mut [u8], stride: usize, (x, y): (usize, usize), block: &[u8; 64]) {
    for (row, values) in block.chunks_exact(8).enumerate() {
        let start = (y + row) * stride + x;
        plane[start..start + 8].copy_from_slice(values);
    }
}

/// Inverse transform: columns first, then rows. The result is centred on zero.
fn inverse(coefficients: &[f32; 64]) -> [f32; 64] {
    let basis = &*BASIS;
    let mut columns = [[0.0_f32; 8]; 8];
    let mut output = [0.0_f32; 64];

    for (v, row) in coefficients.chunks_exact(8).enumerate() {
        for (y, column) in columns.iter_mut().enumerate() {
            add_scaled(column, basis[v][y], row);
        }
    }

    for (row, column) in output.chunks_exact_mut(8).zip(&columns) {
        for (u, &value) in column.iter().enumerate() {
            add_scaled(row, value, &basis[u]);
        }
    }

    output
}

/// Adds `factor * values` to `target`.
fn add_scaled(target: &mut [f32], factor: f32, values: &[f32]) {
    for (target, value) in target.iter_mut().zip(values) {
        *target += factor * value;
    }
}

/// Shifts a centred sample to the range of a pixel and rounds it.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to the range of u8"
)]
fn level(sample: f32) -> u8 {
    (sample + 128.0).round_ties_even().clamp(0.0, 255.0) as u8
}
