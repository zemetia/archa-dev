use rusqlite::{Connection, Transaction};

use crate::Result;

/// Runs `f` in a transaction: commit on `Ok`, roll back on `Err`.
pub fn with_tx<T>(
    conn: &mut Connection,
    f: impl FnOnce(&Transaction<'_>) -> Result<T>,
) -> Result<T> {
    let tx = conn.transaction()?;
    let out = f(&tx)?;
    tx.commit()?;
    Ok(out)
}
