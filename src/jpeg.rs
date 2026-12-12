//! Motion JPEG down to the quantized coefficients, and no further.

use core::fmt;

mod decoder;
#[cfg(feature = "std")]
mod frame;
mod headers;
mod huffman;
mod stream;

pub use decoder::{CodedBlock, Decoder};
#[cfg(feature = "std")]
pub use frame::{Component, Frame};
pub use stream::split;

/// Quantized coefficients of one 8×8 block in natural order: index `8 * v + u`, where `u`
/// counts horizontal and `v` vertical frequency. Index 0 is the absolute DC value.
pub type Block = [i16; 64];

/// Natural index of each coefficient in coding order, from low to high frequencies (T.81,
/// Figure 5).
pub const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// Why an image could not be decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The data ends before the image does.
    Truncated,
    /// The data contradicts itself or the JPEG standard. Names the offending part.
    Corrupt(&'static str),
    /// The memory of a [`Detector`](crate::Detector) is too small. Names the number of blocks
    /// that the image needs.
    OutOfMemory(usize),
    /// Valid JPEG, but outside the subset used by Motion JPEG. Names the feature.
    Unsupported(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "the image data ends early"),
            Self::Corrupt(part) => write!(f, "corrupt image data: {part}"),
            Self::OutOfMemory(blocks) => write!(f, "memory for {blocks} blocks is needed"),
            Self::Unsupported(feature) => write!(f, "unsupported JPEG feature: {feature}"),
        }
    }
}

impl core::error::Error for Error {}
