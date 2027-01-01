use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error(transparent)]
    Database(#[from] archa_database::DatabaseError),
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("stored document is not valid JSON: {0}")]
    Corrupt(#[from] serde_json::Error),
    #[error(transparent)]
    Core(#[from] archa_core::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("cannot locate the data directory: environment variable {0} is not set")]
    NoDataDir(&'static str),
    #[error("not a valid .archa file: {0}")]
    LegacyFormat(String),
    #[error(
        "the file uses format {found}, newer than the {supported} this app reads; update ArchaDev"
    )]
    FutureVersion { found: u32, supported: u32 },
    #[error("cannot save {path}: {reason}")]
    Save { path: String, reason: String },
    #[error("asset not found: {0}")]
    AssetNotFound(String),
    #[error("not implemented yet: {0}")]
    NotImplemented(&'static str),
}

pub type Result<T, E = StorageError> = std::result::Result<T, E>;
