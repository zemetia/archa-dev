use thiserror::Error;

#[derive(Debug, Error)]
pub enum AssetError {
    #[error("refused path \"{0}\": use a relative path inside the asset library")]
    UnsafePath(String),
    #[error("asset not found: {0}")]
    NotFound(String),
    #[error("already exists: {0}")]
    Exists(String),
    #[error("invalid asset request: {0}")]
    Invalid(String),
    #[error("file type not supported: {0}")]
    Unsupported(String),
    #[error("i/o error at {path}: {reason}")]
    Io { path: String, reason: String },
    #[error("bad asset index: {0}")]
    Json(String),
}

impl AssetError {
    pub fn io(path: &std::path::Path, e: &std::io::Error) -> Self {
        Self::Io {
            path: path.display().to_string(),
            reason: e.to_string(),
        }
    }
}

pub type Result<T, E = AssetError> = std::result::Result<T, E>;
