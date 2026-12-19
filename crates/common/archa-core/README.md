# archa-core

Foundation types shared by every crate: IDs and the base error.

## Depends on

`serde`, `thiserror`, `uuid`, `ts-rs` only. Nothing else in the workspace.

**No `tauri` dependency allowed** (enforced by `scripts/check-boundaries.mjs` and `deny.toml`).

## Usage

```rust
use archa_core::Id;

let id = Id::new();
assert_eq!(Id::parse(id.as_str()).unwrap(), id);
```

## Layout

`src/lib.rs` holds public exports only. `src/error.rs` holds this crate's one error type. Logic lives in the
sub-modules; integration tests live in `tests/`.
