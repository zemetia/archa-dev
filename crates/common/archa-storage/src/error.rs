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
    #[error("not implemented yet: {0}")]
    NotImplemented(&'static str),
}

pub type Result<T, E = StorageError> = std::result::Result<T, E>;
