//! The integer inverse transform against an exact one in `f64`.

use mjpeg_vision::{Block, dct};

/// Weight of frequency `u` at sample `x` in the orthonormal transform.
fn weight(u: usize, x: usize) -> f64 {
    let scale = if u == 0 {
        std::f64::consts::FRAC_1_SQRT_2
    } else {
        1.0
    };
    let n = u8::try_from((2 * x + 1) * u).expect("at most 105");
    let angle = f64::from(n) * std::f64::consts::PI / 16.0;
    0.5 * scale * angle.cos()
}

/// Exact inverse transform of dequantized coefficients, rounded and clamped like a pixel.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to the range of u8"
)]
fn reference(block: &Block, table: &[u16; 64]) -> [u8; 64] {
    std::array::from_fn(|index| {
        let (y, x) = (index / 8, index % 8);
        let sample: f64 = (0..64)
            .map(|i| {
                let (v, u) = (i / 8, i % 8);
                f64::from(block[i]) * f64::from(table[i]) * weight(v, y) * weight(u, x)
            })
            .sum();
        (sample + 128.0).round().clamp(0.0, 255.0) as u8
    })
}

/// A small linear congruential generator, so the test needs no dependency.
struct Random(u32);

impl Random {
    /// A value in `-range..=range`.
    fn next(&mut self, range: i16) -> i16 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let span = 2 * u32::from(range.unsigned_abs()) + 1;
        let offset = i32::try_from((self.0 >> 8) % span).expect("small");
        i16::try_from(offset - i32::from(range)).expect("within the range")
    }
}

/// Random sparse blocks with realistic coefficients decode like the exact transform.
#[test]
fn within_one_level_of_the_exact_transform() {
    // Coarser for higher frequencies, as cameras do.
    let table: [u16; 64] =
        std::array::from_fn(|index| u16::try_from(2 + 2 * (index % 8 + index / 8)).expect("small"));
    let mut random = Random(1);

    for _ in 0..2000 {
        let block: Block = std::array::from_fn(|index| match index {
            0 => random.next(60),
            1..16 => random.next(12),
            _ if random.next(3) == 0 => random.next(4),
            _ => 0,
        });

        let ours = dct::pixels(&block, &table);
        let exact = reference(&block, &table);
        for (ours, exact) in ours.iter().zip(&exact) {
            assert!(ours.abs_diff(*exact) <= 1, "{block:?}: {ours} vs {exact}");
        }
    }
}

/// Exact forward transform of a block of centred samples, rounded to whole coefficients.
#[expect(clippy::cast_possible_truncation, reason = "at most 1024 in magnitude")]
fn forward(samples: &[i16; 64]) -> Block {
    std::array::from_fn(|index| {
        let (v, u) = (index / 8, index % 8);
        let sum: f64 = (0..64)
            .map(|i| f64::from(samples[i]) * weight(v, i / 8) * weight(u, i % 8))
            .sum();
        sum.round() as i16
    })
}

/// High-contrast blocks with a step of 1 have the largest valid coefficients, where fixed-point
/// errors are largest.
#[test]
fn within_one_level_for_high_contrast() {
    let mut random = Random(7);

    for _ in 0..500 {
        let samples = std::array::from_fn(|_| match random.next(2) {
            -2 => -128,
            2 => 127,
            _ => random.next(128).min(127),
        });
        let block = forward(&samples);

        let ours = dct::pixels(&block, &[1; 64]);
        let exact = reference(&block, &[1; 64]);
        for (ours, exact) in ours.iter().zip(&exact) {
            assert!(ours.abs_diff(*exact) <= 1, "{block:?}: {ours} vs {exact}");
        }
    }
}

/// Corrupt coefficients and steps neither overflow nor panic.
#[test]
fn survives_extreme_coefficients() {
    for value in [i16::MIN, i16::MAX] {
        let _ = dct::pixels(&[value; 64], &[u16::MAX; 64]);
        let _ = dct::pixels(
            &std::array::from_fn(|i| {
                if i % 2 == 0 {
                    value
                } else {
                    -value.saturating_add(1)
                }
            }),
            &[255; 64],
        );
    }
}
