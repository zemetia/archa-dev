use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ExportError {
    #[error("{0} export is not implemented yet")]
    NotImplemented(&'static str),
    #[error("document is empty: nothing to export")]
    EmptyDocument,
    #[error("node not found: {0}")]
    NodeNotFound(String),
    #[error("export was cancelled")]
    Cancelled,
    #[error("could not write {path}: {reason}")]
    Io { path: String, reason: String },
    #[error("failed to load image {src}: {reason}")]
    ImageLoad { src: String, reason: String },
    #[error("failed to encode {0}")]
    Encode(String),
}

pub type Result<T, E = ExportError> = std::result::Result<T, E>;
