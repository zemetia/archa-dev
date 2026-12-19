use std::path::Path;

use archa_database::{
    Conn, Pool,
    migrate::{self, Migration},
    pool,
};

use crate::{Result, documents::Documents, settings::Settings};

/// Every schema step, in order. Add a file in `migrations/` and a line here.
pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    name: "init",
    sql: include_str!("../migrations/0001_init.sql"),
}];

/// Entry point: owns the pool and hands out repositories.
#[derive(Clone)]
pub struct Storage {
    pool: Pool,
}

impl Storage {
    /// Opens (and migrates) the database at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        Self::from_pool(pool::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::from_pool(pool::open_in_memory()?)
    }

    fn from_pool(pool: Pool) -> Result<Self> {
        let mut conn = pool.get().map_err(archa_database::DatabaseError::from)?;
        migrate::run(&mut conn, MIGRATIONS)?;
        drop(conn);
        Ok(Self { pool })
    }

    pub(crate) fn conn(&self) -> Result<Conn> {
        Ok(self
            .pool
            .get()
            .map_err(archa_database::DatabaseError::from)?)
    }

    #[must_use]
    pub fn documents(&self) -> Documents<'_> {
        Documents::new(self)
    }

    #[must_use]
    pub fn settings(&self) -> Settings<'_> {
        Settings::new(self)
    }
}
