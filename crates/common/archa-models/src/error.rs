use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ModelError {
    #[error("document name must not be empty")]
    EmptyName,
    #[error("unsupported format version {0}")]
    UnsupportedVersion(u32),
    #[error("missing node: {0}")]
    MissingNode(String),
    #[error("page root {0} is not a page node")]
    RootNotPage(String),
    #[error("node stored under key {key} has id {id}")]
    KeyMismatch { key: String, id: String },
    #[error("node {node} is listed as a child of {parent} but has another parent")]
    ParentMismatch { node: String, parent: String },
    #[error("node {0} already exists")]
    DuplicateNode(String),
    #[error("invalid operation: {0}")]
    InvalidOp(String),
}
