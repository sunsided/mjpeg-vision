//! Which blocks changed between two frames, and by how much at least.
//!
//! A quantized value stands for an interval. Two values prove a change only if their
//! intervals do not touch, and the gap between them is the part of the change that is
//! certain. For equal steps `Q` and a difference of `n` steps, the gap is `(n − 1)Q`.
//! Coefficients that flicker between two neighbouring steps therefore count as unchanged,
//! without a threshold to tune.
//!
//! The bound holds for encoders that round to the nearest step. Their own arithmetic and the
//! 8-bit input add errors well below one grey level.

use crate::{Block, Component};

/// Proven change of one block, as root mean square over its pixels in grey levels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Change {
    /// Whether all 64 quantized values are the same. For encoders with a constant table,
    /// this means that nothing visible to the encoder has happened.
    pub identical: bool,
    /// Change of the mean brightness, after removing the shift of the whole frame.
    pub brightness: f32,
    /// Change of coarse structure: `1 ≤ u + v ≤ 2`.
    pub coarse: f32,
    /// Change of edges, texture and detail: `u + v ≥ 3`.
    pub fine: f32,
}

impl Change {
    /// Proven change over all frequencies, in grey levels.
    #[must_use]
    pub fn total(&self) -> f32 {
        self.brightness.hypot(self.structure())
    }

    /// Proven change of everything but the mean brightness, in grey levels. Shadows and
    /// exposure affect it less than [`Change::total`].
    #[must_use]
    pub fn structure(&self) -> f32 {
        self.coarse.hypot(self.fine)
    }
}

/// Comparison of two frames.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameChange {
    /// Change of each block, row by row.
    pub blocks: Vec<Change>,
    /// Median change of the block brightness in grey levels. A value other than zero points
    /// to exposure, gain or lighting, because an object rarely covers half of the frame.
    pub brightness_shift: f32,
}

/// Compares two frames of the same camera.
///
/// The quantization tables may differ. Returns `None` if the grids do.
#[must_use]
pub fn compare(previous: &Component, current: &Component) -> Option<FrameChange> {
    if !previous.same_grid(current) {
        return None;
    }

    let shift = median_dc_shift(previous, current);
    let pairs = previous.blocks().iter().zip(current.blocks());
    let blocks = pairs
        .map(|(a, b)| compare_blocks((a, previous.table()), (b, current.table()), shift))
        .collect();

    Some(FrameChange {
        blocks,
        brightness_shift: shift / 8.0,
    })
}

/// Compares two blocks with their quantization tables. `shift` is the DC change to ignore.
fn compare_blocks(
    (previous, previous_table): (&Block, &[u16; 64]),
    (current, current_table): (&Block, &[u16; 64]),
    shift: f32,
) -> Change {
    let identical = previous == current && previous_table == current_table;
    let mut energy = [0.0_f32; 3];

    if !identical || shift != 0.0 {
        for index in 0..64 {
            let steps = (
                f32::from(previous_table[index]),
                f32::from(current_table[index]),
            );
            let difference = value(current, current_table, index)
                - value(previous, previous_table, index)
                - if index == 0 { shift } else { 0.0 };
            let gap = (difference.abs() - f32::midpoint(steps.0, steps.1)).max(0.0);

            energy[band(index)] += gap * gap;
        }
    }

    let [brightness, coarse, fine] = energy.map(|energy| energy.sqrt() / 8.0);

    Change {
        identical,
        brightness,
        coarse,
        fine,
    }
}

/// Dequantized value of one coefficient.
fn value(block: &Block, table: &[u16; 64], index: usize) -> f32 {
    f32::from(block[index]) * f32::from(table[index])
}

/// Position of a coefficient in the energy array: DC, coarse or fine.
fn band(index: usize) -> usize {
    match index / 8 + index % 8 {
        0 => 0,
        1 | 2 => 1,
        _ => 2,
    }
}

/// Median difference of the DC coefficients.
fn median_dc_shift(previous: &Component, current: &Component) -> f32 {
    let pairs = previous.blocks().iter().zip(current.blocks());
    let mut shifts: Vec<f32> = pairs
        .map(|(a, b)| value(b, current.table(), 0) - value(a, previous.table(), 0))
        .collect();
    let middle = shifts.len() / 2;

    *shifts.select_nth_unstable_by(middle, f32::total_cmp).1
}
