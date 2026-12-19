use archa_database::{
    DatabaseError,
    migrate::{self, Migration},
    pool, tx,
};

const M1: Migration = Migration {
    version: 1,
    name: "t",
    sql: "CREATE TABLE t (id TEXT PRIMARY KEY)",
};
const M2: Migration = Migration {
    version: 2,
    name: "t2",
    sql: "ALTER TABLE t ADD COLUMN v TEXT",
};

#[test]
fn applies_in_order_and_is_idempotent() {
    let pool = pool::open_in_memory().unwrap();
    let mut conn = pool.get().unwrap();
    assert_eq!(migrate::run(&mut conn, &[M1, M2]).unwrap(), 2);
    assert_eq!(migrate::run(&mut conn, &[M1, M2]).unwrap(), 2);
    conn.execute("INSERT INTO t (id, v) VALUES ('a', 'b')", [])
        .unwrap();
}

#[test]
fn refuses_a_database_from_the_future() {
    let pool = pool::open_in_memory().unwrap();
    let mut conn = pool.get().unwrap();
    migrate::run(&mut conn, &[M1, M2]).unwrap();
    assert!(matches!(
        migrate::run(&mut conn, &[M1]),
        Err(DatabaseError::TooNew { .. })
    ));
}

#[test]
fn rolls_back_on_error() {
    let pool = pool::open_in_memory().unwrap();
    let mut conn = pool.get().unwrap();
    migrate::run(&mut conn, &[M1]).unwrap();
    let failed: Result<(), _> = tx::with_tx(&mut conn, |t| {
        t.execute("INSERT INTO t (id) VALUES ('x')", [])?;
        Err(DatabaseError::TooNew {
            found: 9,
            supported: 1,
        })
    });
    assert!(failed.is_err());
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM t", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
}
