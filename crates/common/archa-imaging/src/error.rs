use thiserror::Error;

#[derive(Debug, Error)]
pub enum ImagingError {
    #[error("pixel buffer has {got} bytes, expected {expected} for {width}x{height} RGBA")]
    BadBuffer {
        width: u32,
        height: u32,
        expected: usize,
        got: usize,
    },
    #[error("invalid data URL: {0}")]
    InvalidDataUrl(String),
    #[error("invalid crop rectangle: {0}")]
    InvalidCrop(String),
    #[error("invalid image dimensions: {width}x{height}")]
    InvalidDimensions { width: u32, height: u32 },
    #[error("image codec error: {0}")]
    Codec(String),
}

pub type Result<T, E = ImagingError> = std::result::Result<T, E>;
