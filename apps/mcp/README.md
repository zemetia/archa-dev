# archa-mcp (apps/mcp)

MCP server (JSON-RPC over stdio) exposing the archa-api tools to external agents. Proxies to the running desktop
over local IPC (Windows named pipe with per-user ACL) when open, and falls back to headless mode on the shared v2
data directory when the desktop is closed.

## Depends on

`archa-api` only (never a domain crate directly). When proxying to the desktop, `browser_*` tools are advertised; in
headless mode (`NoBrowser`), `browser_*` tools are omitted.

**No `tauri` dependency allowed** (enforced by `scripts/check-boundaries.mjs` and `deny.toml`).

## Standalone binary

`archa-mcp` is a standalone binary (stdio). Point MCP clients at it; no CLI wrapper needed:

```bash
archa-mcp                      # proxies to running desktop, or opens shared database (ARCHA_DATA_DIR overrides)
archa-mcp --data-dir ./data
```

`archa mcp serve` is an alias for the same server. Document tools take an optional `doc` argument (id, `.archa` path,
or name; default: the active document); global tools (`list_documents`, `open_document`, `new_document`, `browser_*`)
do not.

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
