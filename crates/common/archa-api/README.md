# archa-api

The ONE command layer. Desktop shell, CLI and MCP server all call this and nothing deeper.

## Depends on

`archa-core`, `archa-models`, `archa-storage`, `archa-export`, `archa-imaging`, `archa-ai`, `archa-tools` (not `archa-database`: only
`archa-storage` talks to it). Re-exports `Id`, the models and the export types so callers need only this crate.

**No `tauri` dependency allowed** (enforced by `scripts/check-boundaries.mjs` and `deny.toml`).

## Usage

```rust
use archa_api::Api;

let api = Api::in_memory().unwrap();
let doc = api.create_document("Deck").unwrap();
assert_eq!(api.list_documents().unwrap()[0].id, doc.id);
```

## Layout

`src/lib.rs` holds public exports only. `src/error.rs` holds this crate's one error type. Logic lives in the
sub-modules; integration tests live in `tests/`.
