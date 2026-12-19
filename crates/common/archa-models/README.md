# archa-models

Document schema: document, frame, node, HTML node, slide. Source of the generated TS types.

## Depends on

`archa-core`.

**No `tauri` dependency allowed** (enforced by `scripts/check-boundaries.mjs` and `deny.toml`).

## Usage

```rust
use archa_models::Document;

let doc = Document::new("Pitch deck");
doc.validate().unwrap();
```

## Layout

`src/lib.rs` holds public exports only. `src/error.rs` holds this crate's one error type. Logic lives in the
sub-modules; integration tests live in `tests/`.
