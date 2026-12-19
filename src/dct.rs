//! From coefficients back to pixels, for the few blocks that need it.
//!
//! JPEG uses the orthonormal 8×8 discrete cosine transform. By Parseval's theorem, the sum of
//! squares of a block is the same in both domains, and the DC coefficient is eight times the
//! mean.
//!
//! [`pixels`] is part of the `no_std` core: integers only, no tables in RAM. With the blocks of
//! a [`Decoder`](crate::Decoder), it gives the pixels of an image one block at a time.
//!
//! The inverse transform is the factorization of Arai, Agui and Nakajima, as in libjpeg's
//! `jidctfst.c`: five multiplications per row of eight samples. Its remaining scale factors
//! are applied together with the quantization steps.

use crate::Block;
#[cfg(feature = "std")]
use crate::Component;

/// Fractional bits of the constants in [`inverse`].
const CONSTANT_BITS: u32 = 10;

/// Fractional bits of the samples in both passes of [`pixels`].
const FRACTION_BITS: u32 = 3;

/// Bits of the factor 8 between coefficients and samples: the DC coefficient is 8 times the
/// mean, and the two passes of [`inverse`] give 8 times the samples.
const NORMALIZATION_BITS: u32 = 3;

/// Fractional bits of [`SCALES`] and [`PRESCALE`].
const SCALE_BITS: u32 = 14;

/// Largest magnitude of a dequantized coefficient. Coefficients of 8-bit samples are at most
/// 1024 in magnitude, so a nonzero dequantized value is at most twice that. The limit keeps the integer transform from
/// overflowing on corrupt data: the largest intermediate value is 27 times the limit.
const LIMIT: i32 = 2048;

/// `√2 · cos(kπ/16)` in units of `2^-SCALE_BITS`, with 1 for `k = 0`: the scale factor the
/// factorization leaves to frequency `k`.
const SCALES: [i32; 8] = [16384, 22725, 21407, 19266, 16384, 12873, 8867, 4520];

/// The scale factor of each coefficient in natural order, in units of `2^-SCALE_BITS`. With it,
/// the two passes of [`inverse`] give eight times the samples.
const PRESCALE: [i32; 64] = {
    let mut prescale = [0; 64];
    let mut index = 0;
    while index < 64 {
        prescale[index] = round_shift(SCALES[index / 8] * SCALES[index % 8], SCALE_BITS);
        index += 1;
    }
    prescale
};

/// `√2` in units of `2^-CONSTANT_BITS`.
const SQRT_2: i32 = 1448;

/// `2 cos(π/8)` in units of `2^-CONSTANT_BITS`.
const COS_1: i32 = 1892;

/// `2 (cos(π/8) − cos(3π/8))` in units of `2^-CONSTANT_BITS`.
const COS_DIFFERENCE: i32 = 1108;

/// `2 (cos(π/8) + cos(3π/8))` in units of `2^-CONSTANT_BITS`.
const COS_SUM: i32 = 2676;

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
    let dequantized =
        |index: usize| (i32::from(block[index]) * i32::from(table[index])).clamp(-LIMIT, LIMIT);
    if block[1..].iter().all(|&value| value == 0) {
        return [level(dequantized(0), NORMALIZATION_BITS); 64];
    }

    let mut samples: [i32; 64] = core::array::from_fn(|index| {
        round_shift(
            dequantized(index) * PRESCALE[index],
            SCALE_BITS - FRACTION_BITS,
        )
    });

    for u in 0..8 {
        let column = inverse(core::array::from_fn(|v| samples[8 * v + u]));
        for (v, value) in column.into_iter().enumerate() {
            samples[8 * v + u] = value;
        }
    }

    let mut output = [0; 64];
    for y in 0..8 {
        let row = inverse(core::array::from_fn(|u| samples[8 * y + u]));
        for (x, value) in row.into_iter().enumerate() {
            output[8 * y + x] = level(value, FRACTION_BITS + NORMALIZATION_BITS);
        }
    }

    output
}

/// One-dimensional inverse transform of eight prescaled coefficients, after libjpeg's
/// `jidctfst.c`. The result keeps the fractional bits of the input.
fn inverse(input: [i32; 8]) -> [i32; 8] {
    let multiply = |value: i32, constant: i32| (value * constant) >> CONSTANT_BITS;

    let sum_04 = input[0] + input[4];
    let difference_04 = input[0] - input[4];
    let sum_26 = input[2] + input[6];
    let rotated_26 = multiply(input[2] - input[6], SQRT_2) - sum_26;

    let even = [
        sum_04 + sum_26,
        difference_04 + rotated_26,
        difference_04 - rotated_26,
        sum_04 - sum_26,
    ];

    let sum_53 = input[5] + input[3];
    let difference_53 = input[5] - input[3];
    let sum_17 = input[1] + input[7];
    let difference_17 = input[1] - input[7];

    let common = multiply(difference_53 + difference_17, COS_1);
    let odd_7 = sum_17 + sum_53;
    let odd_6 = common - multiply(difference_53, COS_SUM) - odd_7;
    let odd_5 = multiply(sum_17 - sum_53, SQRT_2) - odd_6;
    let odd_4 = multiply(difference_17, COS_DIFFERENCE) - common + odd_5;

    [
        even[0] + odd_7,
        even[1] + odd_6,
        even[2] + odd_5,
        even[3] - odd_4,
        even[3] + odd_4,
        even[2] - odd_5,
        even[1] - odd_6,
        even[0] - odd_7,
    ]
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
