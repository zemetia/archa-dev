use thiserror::Error;

#[derive(Debug, Error)]
pub enum VideoError {
    #[error("video project not found: {0}")]
    NotFound(String),
    #[error("invalid video project: {0}")]
    Invalid(String),
    #[error("ffmpeg is not installed: install the FFmpeg plugin or put ffmpeg on PATH")]
    FfmpegMissing,
    #[error("ffmpeg failed: {0}")]
    Ffmpeg(String),
    #[error("export was cancelled")]
    Cancelled,
    #[error("i/o error at {path}: {reason}")]
    Io { path: String, reason: String },
    #[error("bad project file: {0}")]
    Json(String),
}

impl VideoError {
    pub(crate) fn io(path: &std::path::Path, e: &std::io::Error) -> Self {
        Self::Io {
            path: path.display().to_string(),
            reason: e.to_string(),
        }
    }
}

pub type Result<T, E = VideoError> = std::result::Result<T, E>;
