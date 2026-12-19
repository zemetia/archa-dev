//! Foundation types: [`Id`], the base [`Error`] and [`APP_NAME`].

mod error;
mod id;

pub use error::{Error, Result};
pub use id::Id;

/// Product name shown in UIs and used for data directories.
pub const APP_NAME: &str = "ArchaDev";
