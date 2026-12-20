//! Generic SQLite plumbing. Domain tables and queries live in `archa-storage`.

mod error;
pub mod lock;
pub mod migrate;
pub mod pool;
pub mod traits;
pub mod tx;

pub use error::{DatabaseError, Result};
pub use pool::{Conn, Pool};
