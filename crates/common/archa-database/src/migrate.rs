use rusqlite::Connection;

use crate::{DatabaseError, Result};

/// One forward-only schema step. Versions must be 1, 2, 3 … without gaps.
#[derive(Clone, Copy, Debug)]
pub struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub sql: &'static str,
}

/// Applies every migration newer than `PRAGMA user_version`, each in its own transaction.
/// Returns the resulting version.
pub fn run(conn: &mut Connection, migrations: &[Migration]) -> Result<u32> {
    let current: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let latest = migrations.iter().map(|m| m.version).max().unwrap_or(0);
    if current > latest {
        return Err(DatabaseError::TooNew {
            found: current,
            supported: latest,
        });
    }
    for m in migrations.iter().filter(|m| m.version > current) {
        let tx = conn.transaction()?;
        let step = tx
            .execute_batch(m.sql)
            .and_then(|()| tx.pragma_update(None, "user_version", m.version));
        step.map_err(|source| DatabaseError::Migration {
            version: m.version,
            name: m.name,
            source,
        })?;
        tx.commit()?;
    }
    Ok(latest.max(current))
}
