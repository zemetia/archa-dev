//! Foundation types: [`Id`], the base [`Error`] and [`APP_NAME`].

mod constants;
mod error;
mod id;

pub use constants::APP_NAME;
pub use error::{Error, Result};
pub use id::Id;
