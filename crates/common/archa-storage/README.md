# archa-storage

Domain persistence: documents, settings and the Electron-era legacy reader, on top of archa-database.
It also owns the shared data directory (`data_dir`): `$ARCHA_DATA_DIR`, else `%APPDATA%\ArchaDev\v2` / the per-OS
equivalent. Desktop, CLI and MCP all call `Storage::open_default()` and so share one SQLite file (WAL, busy timeout,
migrations under a file lock).

## Depends on

`archa-core`, `archa-models`, `archa-database`.

**No `tauri` dependency allowed** (enforced by `scripts/check-boundaries.mjs` and `deny.toml`).

## Usage

```rust
use archa_storage::Storage;
use archa_models::Document;

let storage = Storage::in_memory().unwrap();
let doc = Document::new("Deck");
storage.documents().save(&doc).unwrap();
assert_eq!(storage.documents().list().unwrap().len(), 1);
```

## Layout

`src/lib.rs` holds public exports only. `src/error.rs` holds this crate's one error type. Logic lives in the
sub-modules; integration tests live in `tests/`.
