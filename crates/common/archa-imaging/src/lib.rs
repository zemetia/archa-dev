//! Pure image processing primitives: decode, encode, resize, compress, crop, flip, filters,
//! alpha mask compositing, and chroma key. No file or network IO here.

// Pixel math: every cast below is of a value already clamped to the target range.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

mod chroma;
mod codec;
mod compress;
mod crop;
mod error;
mod filters;
mod image;
mod mask;
mod resize;

pub use chroma::{
    ChromaKey, KeyOptions, KeyResult, KeyStats, Rgb, chroma_key, detect_key, parse_key_color,
};
pub use codec::{
    DEFAULT_JPEG_QUALITY, EMBED_SIDE, MAX_PIXELS, PREVIEW_SIDE, compress_to_fit, decode,
    decode_data_url, encode_data_url, encode_jpeg, encode_png, parse_data_url, sniff_mime,
};
pub use compress::{EncodeFormat, choose_format};
pub use crop::{CropRect, crop, flip};
pub use error::{ImagingError, Result};
pub use filters::{ImageFilters, apply_filters};
pub use image::RgbaImage;
pub use mask::apply_mask;
pub use resize::{fit_within, resize};
