//! Motion detection for cameras that emit JPEG, on a microcontroller.
//!
//! The detector needs no heap and no floating point. It never reconstructs a pixel. For each
//! block it remembers a few low frequencies and reports the block once they have *provably*
//! changed, beyond everything that rounding in the encoder can explain.
//!
//! The reference of a block stays until a change is proven. Slow motion therefore adds up and
//! is found, even if no two consecutive frames differ enough. Something that stays is
//! reported once and then belongs to the scene.
//!
//! A poor image gives a poor reference. Once the camera quantizes a remembered frequency at
//! least twice as finely again, all blocks become the new reference, after the comparison.
//! Slow motion starts to add up anew from there.
//!
//! The mean brightness of the blocks is ignored, because lamps, clouds and automatic exposure
//! change it all the time. [`Report::brightness_shift`] has it for the whole frame.

use crate::{Decoder, Error, ZIGZAG};

/// Finds blocks that changed, with memory provided by the caller.
///
/// `N` is the number of frequencies to remember per block, from 1 to 63. Five cover all
/// structures of half a block and larger. Every one of them costs two bytes per block: at
/// 320×240 pixels and `N = 5`, the memory is 1200 entries or 12 kB.
///
/// ```
/// use mjpeg_vision::{Detector, split};
///
/// # let stream = include_bytes!("../tests/fixtures/visitor.mjpeg");
/// // 160×120 pixels are 20×15 blocks.
/// let mut memory = [[0; 5]; 300];
/// let mut detector = Detector::new(&mut memory, 4);
///
/// for (frame, image) in split(stream).enumerate() {
///     let report = detector.update(image, |_x, _y| ())?;
///     if report.changed >= 3 {
///         println!("frame {frame}: motion in {:?}", report.bounds);
///     }
/// }
/// # Ok::<(), mjpeg_vision::Error>(())
/// ```
#[derive(Debug)]
pub struct Detector<'a, const N: usize> {
    /// Dequantized reference coefficients of each block in coding order, without DC.
    memory: &'a mut [[i16; N]],
    /// Blocks per row and rows of blocks that `memory` describes. Zero before the first frame
    /// and after a damaged one.
    grid: (usize, usize),
    /// Coarsest quantization step behind the references for each remembered frequency.
    steps: [u16; N],
    /// Mean dequantized DC value of the last frame.
    brightness: i32,
    /// Smallest change to report, as the sum of squares that [`distance`] returns.
    threshold: u64,
}

/// What happened in one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    /// Number of blocks in the frame.
    pub blocks: usize,
    /// Number of blocks that changed. Always 0 for a frame without a reference.
    pub changed: usize,
    /// Smallest rectangle around all changed blocks. `None` if there are none.
    pub bounds: Option<Bounds>,
    /// Change of the mean brightness since the last frame in grey levels.
    pub brightness_shift: i16,
    /// Whether this frame had a reference. `false` for the first frame, after a change of the
    /// image size and after a damaged frame.
    pub has_reference: bool,
}

/// A rectangle of blocks. All sides are inclusive. One block is 8×8 pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    /// First column.
    pub left: usize,
    /// First row.
    pub top: usize,
    /// Last column, not below `left`.
    pub right: usize,
    /// Last row, not below `top`.
    pub bottom: usize,
}

impl Bounds {
    /// The smallest rectangle around a block and what was found before.
    fn around(bounds: Option<Self>, x: usize, y: usize) -> Self {
        bounds.map_or(
            Self {
                left: x,
                top: y,
                right: x,
                bottom: y,
            },
            |bounds| Self {
                left: bounds.left.min(x),
                top: bounds.top.min(y),
                right: bounds.right.max(x),
                bottom: bounds.bottom.max(y),
            },
        )
    }
}

impl<'a, const N: usize> Detector<'a, N> {
    /// Starts without a reference.
    ///
    /// `memory` needs one entry per block of the brightness component: width times height,
    /// both divided by 8 and rounded up. Its content does not matter. `threshold` is the
    /// smallest proven change of a block to report, in grey levels of contrast. 4 is a good
    /// start. Higher values ignore more sensor noise.
    pub fn new(memory: &'a mut [[i16; N]], threshold: u8) -> Self {
        const {
            assert!(N >= 1 && N <= 63, "a block has 63 frequencies besides DC");
        }

        Self {
            memory,
            grid: (0, 0),
            steps: [0; N],
            brightness: 0,
            // The distance is twice the change of a coefficient, and a coefficient is eight
            // times the root mean square of the pixels.
            threshold: (16 * u64::from(threshold)).pow(2),
        }
    }

    /// Looks at the next frame and calls `on_change` with the column and row of every block
    /// that changed.
    ///
    /// # Errors
    ///
    /// [`Error::OutOfMemory`] if the image has more blocks than the memory has entries, or the
    /// errors of [`Decoder`] if the image is damaged. Too little memory and damage in the
    /// headers leave the reference as it was. Behind the headers, blocks in front of the damage
    /// may have been reported already, and the next frame becomes the new reference.
    pub fn update(
        &mut self,
        image: &[u8],
        mut on_change: impl FnMut(usize, usize),
    ) -> Result<Report, Error> {
        let mut decoder = Decoder::new(image)?;
        let grid = decoder.grid(0);
        let blocks = grid.0 * grid.1;
        if blocks > self.memory.len() {
            return Err(Error::OutOfMemory(blocks));
        }

        // Invalid until the whole frame has been read.
        let has_reference = core::mem::take(&mut self.grid) == grid;
        if !has_reference {
            self.steps = [0; N];
        }

        let table = *decoder.table(0);
        let steps: [u16; N] = core::array::from_fn(|index| table[ZIGZAG[index + 1]]);
        let is_finer = is_much_finer(&self.steps, &steps);
        let mut report = Report {
            blocks,
            changed: 0,
            bounds: None,
            brightness_shift: 0,
            has_reference,
        };
        let mut brightness = 0_i64;

        for block in &mut decoder {
            let block = block?;
            if block.component != 0 {
                continue;
            }

            brightness += i64::from(block.coefficients[0]) * i64::from(table[0]);
            let values = core::array::from_fn(|index| {
                dequantize(block.coefficients[ZIGZAG[index + 1]], steps[index])
            });
            let reference = &mut self.memory[block.y * grid.0 + block.x];

            let changed =
                has_reference && distance(reference, &values, &self.steps, &steps) > self.threshold;

            if changed || is_finer || !has_reference {
                *reference = values;
            }
            if changed {
                report.changed += 1;
                report.bounds = Some(Bounds::around(report.bounds, block.x, block.y));
                on_change(block.x, block.y);
            }
        }

        if is_finer {
            self.steps = steps;
        }
        self.finish(&mut report, brightness, &steps);
        self.grid = grid;

        Ok(report)
    }

    /// Updates what the next frame needs besides the blocks.
    fn finish(&mut self, report: &mut Report, brightness: i64, steps: &[u16; N]) {
        let blocks = i64::try_from(report.blocks).expect("fewer than 2^27 blocks");
        let brightness = i32::try_from(brightness / blocks).expect("at most 2^31 in magnitude");

        if report.has_reference {
            let shift = (brightness.saturating_sub(self.brightness)) / 8;
            report.brightness_shift = saturate(shift);
        }

        self.brightness = brightness;
        for (coarsest, step) in self.steps.iter_mut().zip(steps) {
            *coarsest = (*coarsest).max(*step);
        }
    }
}

/// Whether a step shrank to half or less. References made with the old steps then hide changes
/// that the new ones would show.
fn is_much_finer<const N: usize>(before: &[u16; N], after: &[u16; N]) -> bool {
    before
        .iter()
        .zip(after)
        .any(|(&before, &after)| before / 2 >= after)
}

/// Proven change between two blocks: the sum of the squared gaps between the intervals that
/// the quantized values stand for, in half steps of one coefficient unit.
fn distance<const N: usize>(
    before: &[i16; N],
    after: &[i16; N],
    steps_before: &[u16; N],
    steps_after: &[u16; N],
) -> u64 {
    let gap = |index: usize| {
        let difference = 2 * i32::from(before[index]).abs_diff(i32::from(after[index]));
        let uncertainty = u32::from(steps_before[index]) + u32::from(steps_after[index]);

        u64::from(difference.saturating_sub(uncertainty))
    };

    (0..N).map(|index| gap(index).pow(2)).sum()
}

/// Multiplies a coefficient with its step. Values that no 8-bit image can produce saturate.
fn dequantize(value: i16, step: u16) -> i16 {
    saturate(i32::from(value).saturating_mul(i32::from(step)))
}

/// Limits a value to 16 bits.
fn saturate(value: i32) -> i16 {
    let limited = value.clamp(i16::MIN.into(), i16::MAX.into());

    i16::try_from(limited).expect("limited to the range of i16")
}
