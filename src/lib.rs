//! Computer vision on the coefficients of Motion JPEG video.
//!
//! A camera that emits Motion JPEG has already transformed every 8×8 block of every frame
//! into spatial frequencies and thrown away what it considered too small to matter. This
//! crate stops decoding right there and reads the answers off the quantized coefficients.
//!
//! Two layers build on each other:
//!
//! - **Core:** [`split`], [`Decoder`] and the motion [`Detector`]. Without the default feature
//!   `std`, this is all there is: `no_std`, no heap, integers only.
//! - **`std`:** `Frame` holds whole frames in memory, and the other modules analyse them.
//!
//! ```mermaid
//! graph LR
//!     stream[MJPEG bytes] --> split --> Decoder --> Detector
//!     Decoder --> frame[Frame]
//!     frame --> features
//!     frame --> change
//!     change -- active blocks --> motion
//!     frame --> motion
//! ```
//!
//! # What a quantized block says
//!
//! A quantized coefficient `q` with the step `Q` stands for an interval: the original value
//! was somewhere in `[(q − ½)Q, (q + ½)Q]`.
//!
//! - Two frames with the same `q` differ by less than `Q`. The quantization table is a
//!   change threshold per frequency that the camera applies for free.
//! - A difference of one step proves nothing, because the value may sit next to a rounding
//!   boundary. A difference of `n` steps proves a change of more than `(n − 1)Q`.
//!   The module `change` reports this proven part only.
//! - The transform is orthonormal, so energies and distances of coefficients are energies and
//!   distances of pixels. All measures in this crate are in grey levels.
//!
//! # Example
//!
//! ```
//! use mjpeg_vision::{Frame, change, split};
//!
//! # let stream = include_bytes!("../tests/fixtures/420.mjpeg");
//! let mut frames = split(stream).map(Frame::decode);
//! let first = frames.next().expect("a frame")?;
//! let second = frames.next().expect("another frame")?;
//!
//! let change = change::compare(first.luma(), second.luma()).expect("same size");
//! let moved = change.blocks.iter().filter(|block| block.total() > 1.0).count();
//! assert!(moved > 0);
//! # Ok::<(), mjpeg_vision::Error>(())
//! ```
#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

#[cfg(feature = "std")]
pub mod change;
#[cfg(feature = "std")]
pub mod dct;
pub mod detect;
#[cfg(feature = "std")]
pub mod features;
mod jpeg;
#[cfg(feature = "std")]
pub mod motion;

pub use detect::Detector;
pub use jpeg::{Block, CodedBlock, Decoder, Error, ZIGZAG, split};
#[cfg(feature = "std")]
pub use jpeg::{Component, Frame};

/// Compiles the examples in the README.
#[cfg(all(doctest, feature = "std"))]
#[doc = include_str!("../README.md")]
struct Readme;
