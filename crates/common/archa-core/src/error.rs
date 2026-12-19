use thiserror::Error;

/// Base error shared by crates that have nothing more specific to say.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum Error {
    #[error("invalid id: {0:?}")]
    InvalidId(String),
    #[error("{kind} not found: {id}")]
    NotFound { kind: &'static str, id: String },
    #[error("invalid value: {0}")]
    Invalid(String),
    #[error("not implemented yet: {0}")]
    NotImplemented(&'static str),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
