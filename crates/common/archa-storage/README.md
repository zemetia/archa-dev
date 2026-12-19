# archa-storage

Domain persistence: documents, settings and the Electron-era legacy reader, on top of archa-database.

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
