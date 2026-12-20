use std::{
    fs::{File, OpenOptions},
    path::Path,
};

use crate::Result;

/// An exclusive advisory lock on a file, held until the value is dropped. Used to serialise schema migrations between
/// processes that open the same database.
#[derive(Debug)]
pub struct FileLock {
    _file: File,
}

/// Creates `path` if needed and blocks until this process holds the exclusive lock on it.
pub fn exclusive(path: &Path) -> Result<FileLock> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    file.lock()?;
    Ok(FileLock { _file: file })
}
