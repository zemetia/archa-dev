use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ModelError {
    #[error("document title must not be empty")]
    EmptyTitle,
    #[error("duplicate node id: {0}")]
    DuplicateId(String),
    #[error("slide {slide} points at missing frame {frame}")]
    DanglingSlide { slide: String, frame: String },
    #[error("unsupported format version {0}")]
    UnsupportedVersion(u32),
}
