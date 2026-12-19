//! Persistence for ArchaDev. Schema in `migrations/`, never inline.

pub mod documents;
mod error;
pub mod legacy;
pub mod settings;
mod store;

pub use error::{Result, StorageError};
pub use store::Storage;
