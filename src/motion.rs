//! Motion vectors for the blocks that changed.
//!
//! The cosine transform is not shift invariant, so coefficients cannot be matched directly.
//! This module reconstructs pixels, but only of the blocks that changed and of their search
//! windows. The search itself is classical exhaustive block matching.

use crate::{Component, dct, features::Features};

/// Largest displacement along each axis, in pixels per frame.
pub const RADIUS: usize = 16;

/// Side length of the compared patch in pixels: the block plus four pixels on each side.
/// The margin makes matches far less ambiguous than the block alone.
const PATCH: usize = 16;

/// Smallest standard deviation of a block, in grey levels, that can anchor a match.
const MIN_CONTRAST: f32 = 2.0;

/// Advantage over zero motion that a displacement needs, in grey levels per pixel.
const ZERO_PREFERENCE: u32 = 1;

/// Number of candidate displacements along each axis.
const CANDIDATES: usize = 2 * RADIUS + 1;

/// Displacement of a block between two frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    /// Pixels moved to the right. At most [`RADIUS`] in either direction.
    pub dx: i8,
    /// Pixels moved down. At most [`RADIUS`] in either direction.
    pub dy: i8,
    /// How much better the match is than the best one elsewhere, from 0 to 1. Low values
    /// mean that the block slides along an edge, repeats, or was hidden before.
    pub confidence: f32,
}

/// Estimates where the changed blocks of `current` came from in `previous`.
///
/// `active` selects the blocks to look at, row by row, for example those with a proven
/// [`change`](crate::change). The result is parallel to it. Entries are `None` for inactive
/// blocks and for blocks without enough contrast.
///
/// Content that entered from outside of the frame has no source. Blocks along that border get
/// the best match inside the frame, which is wrong and can still look confident.
///
/// Returns `None` if the grids or the length of `active` do not match. The cost is about
/// 280,000 pixel comparisons per active block.
#[must_use]
pub fn estimate(
    previous: &Component,
    current: &Component,
    active: &[bool],
) -> Option<Vec<Option<Motion>>> {
    if !previous.same_grid(current) || active.len() != current.blocks().len() {
        return None;
    }

    let mut from = Reconstruction::new(previous);
    let mut to = Reconstruction::new(current);
    let motions = active.iter().enumerate().map(|(index, &active)| {
        let is_candidate = active && has_contrast(current, index);

        is_candidate
            .then(|| match_block(&mut from, &mut to, index))
            .flatten()
    });

    Some(motions.collect())
}

/// Whether a block has enough structure to be recognized elsewhere.
fn has_contrast(component: &Component, index: usize) -> bool {
    let features = Features::new(&component.blocks()[index], component.table());

    features.variance() >= MIN_CONTRAST * MIN_CONTRAST
}

/// Finds the displacement of one block. `None` if the frame is smaller than a patch.
fn match_block(from: &mut Reconstruction, to: &mut Reconstruction, index: usize) -> Option<Motion> {
    let blocks_wide = to.component.blocks_wide();
    let x = patch_origin(index % blocks_wide, to.width)?;
    let y = patch_origin(index / blocks_wide, to.height)?;

    to.ensure((x, y), (x + PATCH, y + PATCH));
    from.ensure(
        (x.saturating_sub(RADIUS), y.saturating_sub(RADIUS)),
        (x + PATCH + RADIUS, y + PATCH + RADIUS),
    );

    let patch = to.patch((x, y));
    let costs = Costs::measure(&patch, from, (x, y));

    Some(costs.best_motion())
}

/// First pixel of the patch around a block along one axis, moved inside the frame.
fn patch_origin(block: usize, size: usize) -> Option<usize> {
    let last = size.checked_sub(PATCH)?;

    Some((8 * block).saturating_sub((PATCH - 8) / 2).min(last))
}

/// Pixels of a patch, row by row.
type Patch = [[u8; PATCH]; PATCH];

/// Matching cost of every candidate displacement of one patch.
struct Costs {
    /// Sums of absolute differences, indexed by source row and column relative to the
    /// patch. `u32::MAX` marks sources outside of the frame.
    sums: [[u32; CANDIDATES]; CANDIDATES],
}

impl Costs {
    /// Compares the patch at `(x, y)` with all sources within the search radius.
    fn measure(patch: &Patch, from: &Reconstruction, (x, y): (usize, usize)) -> Self {
        let mut sums = [[u32::MAX; CANDIDATES]; CANDIDATES];

        for (row, sums) in sums.iter_mut().enumerate() {
            let Some(source_y) = source(y + row, from.height) else {
                continue;
            };

            for (column, sum) in sums.iter_mut().enumerate() {
                if let Some(source_x) = source(x + column, from.width) {
                    *sum = absolute_differences(patch, &from.patch((source_x, source_y)));
                }
            }
        }

        Self { sums }
    }

    /// The cheapest displacement. Standing still wins unless another one is clearly better,
    /// and shorter displacements win ties.
    fn best_motion(&self) -> Motion {
        let still = (RADIUS, RADIUS);
        let best = self
            .candidates()
            .min_by_key(|&(position, sum)| (sum, length(position)));
        let (position, sum) = best.unwrap_or((still, 0));
        let margin = ZERO_PREFERENCE * 256;
        let still_sum = self.sums[RADIUS][RADIUS];

        let (position, sum) = if sum.saturating_add(margin) < still_sum {
            (position, sum)
        } else {
            (still, still_sum)
        };

        Motion {
            dx: displacement(position.0),
            dy: displacement(position.1),
            confidence: self.confidence(position, sum),
        }
    }

    /// Relative advantage of a match over the best one more than two pixels away.
    fn confidence(&self, (column, row): (usize, usize), sum: u32) -> f32 {
        let elsewhere = self
            .candidates()
            .filter(|((x, y), _)| x.abs_diff(column).max(y.abs_diff(row)) > 2)
            .map(|(_, sum)| sum)
            .min();

        match elsewhere {
            Some(elsewhere) if elsewhere > sum => 1.0 - ratio(sum, elsewhere),
            _ => 0.0,
        }
    }

    /// All valid candidates: position as column and row, and cost.
    fn candidates(&self) -> impl Iterator<Item = ((usize, usize), u32)> {
        let rows = self.sums.iter().enumerate();
        let all =
            rows.flat_map(|(y, sums)| sums.iter().enumerate().map(move |(x, &sum)| ((x, y), sum)));

        all.filter(|&(_, sum)| sum != u32::MAX)
    }
}

/// Source coordinate along an axis of length `size`, given the patch origin plus the position
/// of a candidate. `None` if the source leaves the frame.
fn source(shifted: usize, size: usize) -> Option<usize> {
    shifted
        .checked_sub(RADIUS)
        .filter(|source| source + PATCH <= size)
}

/// Squared length of the displacement at a position in the cost array.
fn length((column, row): (usize, usize)) -> usize {
    column.abs_diff(RADIUS).pow(2) + row.abs_diff(RADIUS).pow(2)
}

/// Displacement for a position in the cost array. The source lies opposite to the motion.
fn displacement(position: usize) -> i8 {
    let position = i8::try_from(position).expect("at most 32");
    let radius = i8::try_from(RADIUS).expect("at most 16");

    radius - position
}

/// Quotient of two costs. Both are at most `255 * 256`.
fn ratio(numerator: u32, denominator: u32) -> f32 {
    let convert = |cost: u32| f32::from(u16::try_from(cost).unwrap_or(u16::MAX));

    convert(numerator) / convert(denominator)
}

/// Sum of absolute differences of two patches.
fn absolute_differences(a: &Patch, b: &Patch) -> u32 {
    const { assert!(PATCH * PATCH * 255 <= u16::MAX as usize) };
    let pixels = a.as_flattened().iter().zip(b.as_flattened());

    // 16 bits hold the whole sum, and more of them fit into a vector register.
    pixels
        .map(|(a, b)| u16::from(a.abs_diff(*b)))
        .sum::<u16>()
        .into()
}

/// Pixels of a component that are reconstructed when they are first needed.
struct Reconstruction<'a> {
    /// Source of the coefficients.
    component: &'a Component,
    /// Pixels per row.
    width: usize,
    /// Rows of pixels.
    height: usize,
    /// Pixels, row by row. Only valid where `done` is set.
    pixels: Vec<u8>,
    /// Which blocks are reconstructed.
    done: Vec<bool>,
}

impl<'a> Reconstruction<'a> {
    /// Prepares a component without reconstructing anything.
    fn new(component: &'a Component) -> Self {
        Self {
            component,
            width: 8 * component.blocks_wide(),
            height: 8 * component.blocks_high(),
            pixels: vec![0; 64 * component.blocks().len()],
            done: vec![false; component.blocks().len()],
        }
    }

    /// Reconstructs all blocks that touch the pixels from `start` up to but excluding `end`.
    /// The part outside of the frame is ignored.
    fn ensure(&mut self, start: (usize, usize), end: (usize, usize)) {
        let columns = start.0 / 8..end.0.min(self.width).div_ceil(8);

        for row in start.1 / 8..end.1.min(self.height).div_ceil(8) {
            for column in columns.clone() {
                self.ensure_block(column, row);
            }
        }
    }

    /// Reconstructs one block unless that has happened before.
    fn ensure_block(&mut self, column: usize, row: usize) {
        let index = row * self.component.blocks_wide() + column;
        if std::mem::replace(&mut self.done[index], true) {
            return;
        }

        let block = dct::pixels(&self.component.blocks()[index], self.component.table());
        dct::write(&mut self.pixels, self.width, (8 * column, 8 * row), &block);
    }

    /// Copies the patch at `(x, y)`, which must lie inside the frame.
    fn patch(&self, (x, y): (usize, usize)) -> Patch {
        std::array::from_fn(|row| {
            let start = (y + row) * self.width + x;
            *self.pixels[start..]
                .first_chunk()
                .expect("the patch is inside the frame")
        })
    }
}
