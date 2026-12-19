use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ImagingError {
    #[error("pixel buffer has {got} bytes, expected {expected} for {width}x{height} RGBA")]
    BadBuffer {
        width: u32,
        height: u32,
        expected: usize,
        got: usize,
    },
}

pub type Result<T, E = ImagingError> = std::result::Result<T, E>;
