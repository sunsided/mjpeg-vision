//! From coefficients back to pixels, for the few blocks that need it.
//!
//! JPEG uses the orthonormal 8×8 discrete cosine transform. By Parseval's theorem, the sum of
//! squares of a block is the same in both domains, and the DC coefficient is eight times the
//! mean.
//!
//! [`pixels`] is part of the `no_std` core: integers only, no tables in RAM. With the blocks of
//! a [`Decoder`](crate::Decoder), it gives the pixels of an image one block at a time.

use crate::Block;
#[cfg(feature = "std")]
use crate::Component;

/// Fractional bits of [`BASIS`].
const PRECISION: u32 = 13;

/// Fractional bits kept between the two passes of [`pixels`].
const PASS_BITS: u32 = 1;

/// Largest magnitude of a dequantized coefficient. Blocks of 8-bit samples stay below 2048 plus
/// half a step, and a step above 4096 always quantizes them to zero. The limit keeps the
/// integer transform from overflowing on corrupt data.
const LIMIT: i32 = 4096;

/// `cos(kπ/16) / 2` in units of `2^-PRECISION`, for `k` from 0 to 8.
const HALF_COSINES: [i32; 9] = [4096, 4017, 3784, 3406, 2896, 2276, 1567, 799, 0];

/// The transform as a matrix: `BASIS[u][x]` is the weight of frequency `u` at sample `x`, in
/// units of `2^-PRECISION`. The constant row 0 is `1/√8 = cos(4π/16) / 2`.
const BASIS: [[i32; 8]; 8] = {
    let mut basis = [[HALF_COSINES[4]; 8]; 8];
    let mut u = 1;
    while u < 8 {
        let mut x = 0;
        while x < 8 {
            basis[u][x] = half_cosine((2 * x + 1) * u);
            x += 1;
        }
        u += 1;
    }
    basis
};

/// `cos(nπ/16) / 2` for any `n`, from the first quadrant by symmetry.
const fn half_cosine(n: usize) -> i32 {
    match n % 32 {
        n @ 0..=8 => HALF_COSINES[n],
        n @ 9..=16 => -HALF_COSINES[16 - n],
        n @ 17..=24 => -HALF_COSINES[n - 16],
        n => HALF_COSINES[32 - n],
    }
}

/// Multiplies a block with its quantization steps.
#[cfg(feature = "std")]
#[must_use]
pub fn dequantize(block: &Block, table: &[u16; 64]) -> [f32; 64] {
    std::array::from_fn(|index| f32::from(block[index]) * f32::from(table[index]))
}

/// Reconstructs the 64 pixels of a block, row by row.
///
/// Integers only, so it suits microcontrollers without a floating point unit. The result is
/// within one grey level of an exact transform.
///
/// ```
/// use mjpeg_vision::dct;
///
/// let mut block = [0_i16; 64];
/// block[0] = 10; // Mean of 10 × 16 / 8 = 20 levels above mid-grey.
/// assert_eq!(dct::pixels(&block, &[16; 64]), [148; 64]);
/// ```
#[must_use]
pub fn pixels(block: &Block, table: &[u16; 64]) -> [u8; 64] {
    let coefficients: [i32; 64] = core::array::from_fn(|index| {
        (i32::from(block[index]) * i32::from(table[index])).clamp(-LIMIT, LIMIT)
    });
    if block[1..].iter().all(|&value| value == 0) {
        return [level(coefficients[0], 3); 64];
    }

    let columns = inverse_columns(&coefficients);
    let mut output = [0; 64];

    for (y, row) in output.chunks_exact_mut(8).enumerate() {
        for (x, pixel) in row.iter_mut().enumerate() {
            let sum = (0..8).map(|u| columns[y][u] * BASIS[u][x]).sum();
            *pixel = level(sum, PRECISION + PASS_BITS);
        }
    }

    output
}

/// First pass: the vertical transform of each column. `columns[y][u]` holds row `y` of
/// frequency column `u`, with [`PASS_BITS`] fractional bits.
fn inverse_columns(coefficients: &[i32; 64]) -> [[i32; 8]; 8] {
    let mut columns = [[0; 8]; 8];

    for (y, row) in columns.iter_mut().enumerate() {
        for (u, value) in row.iter_mut().enumerate() {
            let sum: i32 = (0..8).map(|v| coefficients[8 * v + u] * BASIS[v][y]).sum();
            *value = round_shift(sum, PRECISION - PASS_BITS);
        }
    }

    columns
}

/// Divides by `2^shift`, rounding halves up.
const fn round_shift(value: i32, shift: u32) -> i32 {
    (value + (1 << (shift - 1))) >> shift
}

/// Shifts a centred sample with `shift` fractional bits to the range of a pixel.
#[expect(clippy::cast_sign_loss, reason = "clamped to the range of u8")]
fn level(sample: i32, shift: u32) -> u8 {
    (round_shift(sample, shift) + 128).clamp(0, 255) as u8
}

/// Reconstructs a whole component: `8 * blocks_wide` pixels per row, `8 * blocks_high` rows.
#[cfg(feature = "std")]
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
#[cfg(feature = "std")]
pub(crate) fn write(plane: &mut [u8], stride: usize, (x, y): (usize, usize), block: &[u8; 64]) {
    for (row, values) in block.chunks_exact(8).enumerate() {
        let start = (y + row) * stride + x;
        plane[start..start + 8].copy_from_slice(values);
    }
}
