use std::path::Path;

use r2d2_sqlite::SqliteConnectionManager;

use crate::Result;

pub type Pool = r2d2::Pool<SqliteConnectionManager>;
pub type Conn = r2d2::PooledConnection<SqliteConnectionManager>;

/// Per-connection setup for file databases. The busy timeout comes first so that switching to WAL waits for another
/// process (desktop, CLI and MCP share one file) instead of failing with `SQLITE_BUSY`.
const FILE_INIT: &str =
    "PRAGMA busy_timeout = 5000; PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;";

/// Opens (creating if needed) a file database in WAL mode with foreign keys on and a 5 s busy timeout.
pub fn open(path: &Path) -> Result<Pool> {
    let manager = SqliteConnectionManager::file(path).with_init(|c| c.execute_batch(FILE_INIT));
    Ok(r2d2::Pool::builder().max_size(8).build(manager)?)
}

/// A private in-memory database. One connection only: every in-memory connection is its own database.
pub fn open_in_memory() -> Result<Pool> {
    let manager = SqliteConnectionManager::memory()
        .with_init(|c| c.execute_batch("PRAGMA foreign_keys = ON;"));
    Ok(r2d2::Pool::builder().max_size(1).build(manager)?)
}
