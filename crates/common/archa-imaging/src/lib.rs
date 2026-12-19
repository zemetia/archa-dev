//! Image processing primitives. No file or network IO here.

// Pixel math: every cast below is of a value already clamped to the target range.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

mod chroma;
mod compress;
mod error;
mod image;
mod resize;

pub use chroma::ChromaKey;
pub use compress::{EncodeFormat, choose_format};
pub use error::{ImagingError, Result};
pub use image::RgbaImage;
pub use resize::fit_within;
