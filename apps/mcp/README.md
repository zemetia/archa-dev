# archa-mcp (apps/mcp)

MCP server (JSON-RPC over stdio) exposing the archa-api tools to external agents.

## Depends on

`archa-api` only (never a domain crate directly). The host decides where the database lives (`archa mcp serve` opens
the shared one); this crate has no browser, so `browser_*` tools are never listed.

**No `tauri` dependency allowed** (enforced by `scripts/check-boundaries.mjs` and `deny.toml`).

## Standalone binary

`archa-mcp` is a standalone binary (stdio). Point MCP clients at it; no desktop app or CLI needed:

```bash
archa-mcp                      # shared database (ARCHA_DATA_DIR overrides)
archa-mcp --data-dir ./data
```

`archa mcp serve` is an alias for the same server. Document tools take a `document` argument; global tools
(`browser_*`, when the host injects a browser) do not.

## Usage

```rust
use std::sync::Arc;
use archa_api::Api;
use archa_mcp::McpServer;
use serde_json::json;

let server = McpServer::new(Arc::new(Api::in_memory().unwrap()));
let reply = server.handle(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}));
assert!(reply.is_some());
```

## Layout

`src/lib.rs` holds public exports only. `src/error.rs` holds this crate's one error type. Logic lives in the
sub-modules; integration tests live in `tests/`.
