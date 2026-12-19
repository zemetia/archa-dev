use std::path::Path;

use r2d2_sqlite::SqliteConnectionManager;

use crate::Result;

pub type Pool = r2d2::Pool<SqliteConnectionManager>;
pub type Conn = r2d2::PooledConnection<SqliteConnectionManager>;

/// Opens (creating if needed) a file database in WAL mode with foreign keys on.
pub fn open(path: &Path) -> Result<Pool> {
    let manager = SqliteConnectionManager::file(path)
        .with_init(|c| c.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;"));
    Ok(r2d2::Pool::builder().max_size(8).build(manager)?)
}

/// A private in-memory database. One connection only: every in-memory connection is its own database.
pub fn open_in_memory() -> Result<Pool> {
    let manager = SqliteConnectionManager::memory()
        .with_init(|c| c.execute_batch("PRAGMA foreign_keys = ON;"));
    Ok(r2d2::Pool::builder().max_size(1).build(manager)?)
}
