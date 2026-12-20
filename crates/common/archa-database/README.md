# archa-database

SQLite foundation: connection pool, versioned migrations, transactions, entity trait (Yaak yaak-database pattern).

## Depends on

`rusqlite` (bundled SQLite), `r2d2`, `r2d2_sqlite`. Knows nothing about ArchaDev's domain.
File databases open in WAL mode with a 5 s busy timeout; `lock::exclusive` is the cross-process lock used around migrations.

**No `tauri` dependency allowed** (enforced by `scripts/check-boundaries.mjs` and `deny.toml`).

## Usage

```rust
use archa_database::{migrate::Migration, pool};

let pool = pool::open_in_memory().unwrap();
let mut conn = pool.get().unwrap();
archa_database::migrate::run(&mut conn, &[Migration { version: 1, name: "t", sql: "CREATE TABLE t (id TEXT)" }]).unwrap();
```

## Layout

`src/lib.rs` holds public exports only. `src/error.rs` holds this crate's one error type. Logic lives in the
sub-modules; integration tests live in `tests/`.
