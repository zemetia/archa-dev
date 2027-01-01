use thiserror::Error;

/// One error for every front end. `code()` is stable and safe to show to scripts.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error(transparent)]
    Core(#[from] archa_core::Error),
    #[error(transparent)]
    Model(#[from] archa_models::ModelError),
    #[error(transparent)]
    Storage(#[from] archa_storage::StorageError),
    #[error(transparent)]
    Export(#[from] archa_export::ExportError),
    #[error(transparent)]
    Tool(#[from] archa_tools::ToolError),
    #[error(transparent)]
    Video(#[from] archa_video::VideoError),
    #[error(transparent)]
    Asset(#[from] archa_assets::AssetError),
    #[error(transparent)]
    Imaging(#[from] archa_imaging::ImagingError),
    #[error(transparent)]
    Ai(#[from] archa_ai::AiError),
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("document not found: {0}")]
    NotFound(String),
    #[error("more than one document is called {0}: pass its id")]
    Ambiguous(String),
    #[error("{0}")]
    Unsupported(String),
    #[error("a job with id {0} is already running")]
    JobRunning(String),
    #[error("document conflict: {0}")]
    Conflict(String),
    #[error(
        "plugin \"{0}\" is not installed. Ask the user to install it from Settings → Plugin before retrying (do not auto-install)."
    )]
    PluginNotInstalled(String),
    #[error("ipc: {0}")]
    Ipc(String),
    #[error("{message}")]
    Remote { code: String, message: String },
}

impl ApiError {
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Core(_) => "core",
            Self::Model(_) => "model",
            Self::Storage(_) => "storage",
            Self::Export(archa_export::ExportError::NotImplemented(_))
            | Self::Ai(archa_ai::AiError::NotImplemented) => "not_implemented",
            Self::Export(archa_export::ExportError::Cancelled)
            | Self::Video(archa_video::VideoError::Cancelled) => "cancelled",
            Self::Export(_) => "export",
            Self::Video(archa_video::VideoError::FfmpegMissing) => "ffmpeg_missing",
            Self::Tool(_) => "tool",
            Self::Imaging(_) => "imaging",
            Self::Ai(_) => "ai",
            Self::Json(_) => "json",
            Self::NotFound(_)
            | Self::Video(archa_video::VideoError::NotFound(_))
            | Self::Asset(archa_assets::AssetError::NotFound(_)) => "not_found",
            Self::Ambiguous(_) => "ambiguous",
            Self::Unsupported(_) => "unsupported",
            Self::JobRunning(_) => "job_running",
            Self::Conflict(_) => "conflict",
            Self::PluginNotInstalled(_) => "plugin_not_installed",
            Self::Ipc(_) => "ipc",
            Self::Video(_) => "video",
            Self::Asset(_) => "asset",
            Self::Remote { code, .. } => match code.as_str() {
                "core" => "core",
                "model" => "model",
                "storage" => "storage",
                "not_implemented" => "not_implemented",
                "cancelled" => "cancelled",
                "export" => "export",
                "tool" => "tool",
                "video" => "video",
                "asset" => "asset",
                "ffmpeg_missing" => "ffmpeg_missing",
                "imaging" => "imaging",
                "ai" => "ai",
                "json" => "json",
                "not_found" => "not_found",
                "ambiguous" => "ambiguous",
                "unsupported" => "unsupported",
                "job_running" => "job_running",
                "conflict" => "conflict",
                "plugin_not_installed" => "plugin_not_installed",
                "ipc" => "ipc",
                _ => "remote",
            },
        }
    }
}

pub type Result<T, E = ApiError> = std::result::Result<T, E>;
