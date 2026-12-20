//! Foundation types: [`Id`], [`JobId`], [`CancelToken`], the base [`Error`] and [`APP_NAME`].
//! With the `ts` feature the id types also derive ts-rs `TS`.

mod constants;
mod error;
mod id;
mod job;

pub use constants::APP_NAME;
pub use error::{Error, Result};
pub use id::Id;
pub use job::{CancelToken, JobId};
