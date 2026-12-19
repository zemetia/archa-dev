use rusqlite::{Connection, OptionalExtension, Row};

use crate::Result;

/// A row type stored in a table with a text primary key column named `id`.
pub trait Entity: Sized {
    const TABLE: &'static str;

    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self>;
}

/// `SELECT * FROM <table> WHERE id = ?`.
pub fn find_by_id<E: Entity>(conn: &Connection, id: &str) -> Result<Option<E>> {
    let sql = format!("SELECT * FROM {} WHERE id = ?1", E::TABLE);
    Ok(conn.query_row(&sql, [id], E::from_row).optional()?)
}
