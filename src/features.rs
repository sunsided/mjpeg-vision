//! What a single block reveals about the scene, without a second frame.

use crate::{Block, Component, dct};

/// Description of one block. Energies are variances in squared grey levels, so they compare
/// across frames with different quantization tables.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Features {
    /// Mean brightness in grey levels, about 0 to 255.
    pub mean: f32,
    /// Variance from coarse structure such as gradients and shading: `1 ≤ u + v ≤ 2`.
    pub low: f32,
    /// Variance from edges and texture: `3 ≤ u + v ≤ 6`.
    pub mid: f32,
    /// Variance from fine detail, noise and sharp edges: `u + v ≥ 7`.
    pub high: f32,
    /// Direction in which the brightness rises, in radians from the x axis towards the
    /// y axis, which points down. Edges run perpendicular to it. `None` without a gradient.
    pub gradient: Option<f32>,
}

impl Features {
    /// Describes one block that was quantized with `table`.
    #[must_use]
    pub fn new(block: &Block, table: &[u16; 64]) -> Self {
        let coefficients = dct::dequantize(block, table);
        let mut bands = [0.0; 3];

        for (index, value) in coefficients.iter().enumerate().skip(1) {
            bands[band(index)] += value * value / 64.0;
        }

        Self {
            mean: coefficients[0] / 8.0 + 128.0,
            low: bands[0],
            mid: bands[1],
            high: bands[2],
            gradient: gradient(&coefficients),
        }
    }

    /// Whether the encoder kept nothing but the mean. The surface is uniform, or its
    /// structure is weaker than the quantizer can represent.
    #[must_use]
    pub fn is_flat(&self) -> bool {
        self.variance() == 0.0
    }

    /// Variance of the pixels in the block, in squared grey levels.
    #[must_use]
    pub fn variance(&self) -> f32 {
        self.low + self.mid + self.high
    }
}

/// Describes every block of a component, row by row.
#[must_use]
pub fn describe(component: &Component) -> Vec<Features> {
    let blocks = component.blocks().iter();

    blocks
        .map(|block| Features::new(block, component.table()))
        .collect()
}

/// Band of an AC coefficient: 0 for low, 1 for mid, 2 for high.
fn band(index: usize) -> usize {
    match index / 8 + index % 8 {
        0..=2 => 0,
        3..=6 => 1,
        _ => 2,
    }
}

/// Direction of the brightness gradient from the two lowest AC coefficients. Both cosines
/// fall along their axis, which flips the sign.
fn gradient(coefficients: &[f32; 64]) -> Option<f32> {
    let (x, y) = (-coefficients[1], -coefficients[8]);

    (x != 0.0 || y != 0.0).then(|| y.atan2(x))
}
