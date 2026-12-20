use std::fs::OpenOptions;

use archa_database::{lock, pool};

#[test]
fn file_databases_use_wal_and_a_busy_timeout() {
    let dir = tempfile::tempdir().unwrap();
    let pool = pool::open(&dir.path().join("t.db")).unwrap();
    let conn = pool.get().unwrap();
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    let ms: i64 = conn
        .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ms, 5000);
}

#[test]
fn the_file_lock_is_exclusive_until_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.lock");
    let guard = lock::exclusive(&path).unwrap();
    let other = OpenOptions::new().write(true).open(&path).unwrap();
    assert!(other.try_lock().is_err());
    drop(guard);
    assert!(other.try_lock().is_ok());
}
