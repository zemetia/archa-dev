use std::path::Path;

use archa_database::{
    Conn, Pool, lock,
    migrate::{self, Migration},
    pool,
};

use crate::{Result, data_dir, documents::Documents, settings::Settings};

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
    /// Opens (and migrates) the database at `path`. Migrations run under a file lock (`<path>.lock` with the extension
    /// replaced), so several processes can start at once.
    pub fn open(path: &Path) -> Result<Self> {
        let _migration_lock = lock::exclusive(&path.with_extension("lock"))?;
        Self::from_pool(pool::open(path)?)
    }

    /// Opens the database inside `dir`, creating the directory if needed.
    pub fn open_in_dir(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        Self::open(&data_dir::db_path(dir))
    }

    /// Opens the database in the shared data directory ([`data_dir::default_data_dir`]).
    pub fn open_default() -> Result<Self> {
        Self::open_in_dir(&data_dir::default_data_dir()?)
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
