use rusqlite::OptionalExtension;

use crate::{Result, Storage};

/// String key/value settings. Secrets (API keys) do NOT belong here: they go to the OS credential store.
pub struct Settings<'a> {
    store: &'a Storage,
}

impl<'a> Settings<'a> {
    pub(crate) fn new(store: &'a Storage) -> Self {
        Self { store }
    }

    pub fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .store
            .conn()?
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.store.conn()?.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            [key, value],
        )?;
        Ok(())
    }
}
