use thiserror::Error;

#[derive(Debug, Error)]
pub enum BgError {
    #[error("pixel buffer has {got} bytes, expected {expected} for {width}x{height} RGBA")]
    BadBuffer {
        width: u32,
        height: u32,
        expected: usize,
        got: usize,
    },
    #[error("unknown model: {0}")]
    UnknownModel(String),
    #[error("model {model} does not have a {precision} variant")]
    UnsupportedPrecision { model: String, precision: String },
    #[error("model file not found: {0}")]
    ModelMissing(String),
    #[error("runtime library not found: {0}")]
    RuntimeMissing(String),
    #[error("image decode failed: {0}")]
    Decode(String),
    #[error("image encode failed: {0}")]
    Encode(String),
    #[error("inference failed: {0}")]
    Inference(String),
    #[error("no clear subject found in this image")]
    NoSubject,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T, E = BgError> = std::result::Result<T, E>;
