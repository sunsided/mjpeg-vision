//! Integration tests: the decoder against ffmpeg, the analysis against synthetic scenes.

#[cfg(feature = "std")]
mod analysis;
mod dct;
#[cfg(feature = "std")]
mod decoder;
mod detector;
#[cfg(feature = "std")]
mod scene;
