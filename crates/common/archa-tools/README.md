# archa-tools

Tools exposed to the AI agent (and, through archa-mcp, to external agents): a registry plus built-ins.

## Depends on

`archa-core`, `archa-models`.

**No `tauri` dependency allowed** (enforced by `scripts/check-boundaries.mjs` and `deny.toml`).

## Usage

```rust
use archa_tools::{ToolContext, ToolRegistry};
use archa_models::Document;

let registry = ToolRegistry::with_builtins();
let mut ctx = ToolContext::new(Document::new("Deck"));
let out = registry.call("list_frames", serde_json::json!({}), &mut ctx).unwrap();
assert_eq!(out["frames"].as_array().unwrap().len(), 0);
```

## Layout

`src/lib.rs` holds public exports only. `src/error.rs` holds this crate's one error type. Logic lives in the
sub-modules; integration tests live in `tests/`.
