# ADR-0007: Local desktop IPC endpoint and `archa-mcp` proxy / headless fallback

- Status: accepted
- Date: 2026-12-21
- Deciders: owner (Zemetia)

## Context

In ArchaDev v1 (Electron), external agents (`archa mcp`) connect to the running app over a local socket/named pipe so
tool calls read and mutate the live open canvas, falling back (with `--headless`) when the app is closed.

In Stage 1 of the v2 rewrite ([ADR-0004](0004-mcp-as-an-app.md), [ADR-0005](0005-runtime-contracts.md)), `archa-mcp`
opened `Api::open_default()` directly in its own process. That shares SQLite (`archa.db`), but cannot see documents
opened in memory by the desktop app (such as read-only `.archa` files that have not been saved into the store) or drive
the desktop's in-app WebView2 browser (`TauriBrowser`).

## Decision

1. **Local IPC endpoint hosted by the desktop (`archa-api::ipc`).**
   - When the desktop shell starts (`apps/desktop/src/setup.rs`), it spawns `IpcServer::start_in_dir(api, &data_dir)`
     in the background, exposing `Api` (`ping`, `tools/list`, `tools/call`, and `documents/*`) as newline-delimited
     JSON-RPC 2.0.
   - **Windows transport & auth:** a Windows named pipe `\\.\pipe\archadev-v2-<user>-<sha256_12(data_dir)>` created
     with `FILE_FLAG_FIRST_PIPE_INSTANCE` (prevents squatting), `PIPE_REJECT_REMOTE_CLIENTS` (blocks network/SMB
     clients), and `WRITE_DAC` so `windows-acl` strips `Everyone` (`S-1-1-0`), `Anonymous` (`S-1-5-7`), and
     `Network` (`S-1-5-2`) from the DACL and grants `FILE_ALL_ACCESS` to the current Windows user only. No bearer token
     file is needed; authentication is enforced by the OS pipe ACL.
   - **Unix transport & auth:** a domain socket `<data_dir>/runtime/desktop-<tag>.sock` with permissions `0600`.
   - **Discovery:** once bound and restricted, the server writes `<data_dir>/runtime/desktop.json` (`pid`, `endpoint`,
     `startedAt`, `version`) atomically, and removes it on clean shutdown if it still owns the entry.
2. **Automatic proxy with headless fallback in `apps/mcp`.**
   - `archa-mcp` (and `archa mcp serve`) uses `McpServer::in_data_dir(data_dir)`:
     - When `IpcClient::connect_data_dir(&data_dir)` succeeds, `tools/list` and `tools/call` proxy over the pipe to the
       running desktop's `Api`, seeing live open documents, active document selection, and unsaved `.archa` sessions.
     - When the desktop is not running (pipe absent / connection refused), or if the desktop exits mid-session
       (`ApiError::Ipc` transport failure), `apps/mcp` falls back to an in-process `Api::open_in_dir(&data_dir)` on the
       shared v2 SQLite store.
     - Tool-level errors (`not_found`, `unsupported`, `browser_unavailable`) are returned as MCP `isError: true` and do
       not trigger fallback.
3. **Browser tools over the pipe.**
   - Because `apps/desktop` injects `TauriBrowser` via `Api::with_browser`, the desktop `Api` already registers
     `browser_navigate`, `browser_click`, `browser_type`, `browser_screenshot`, and `browser_read_source` as
     `ToolScope::Global` tools.
   - IPC requests dispatch via `tokio::task::spawn_blocking` off the Tauri UI thread (required by ADR-0006), so all
     five `browser_*` tools are automatically reachable over the pipe when the desktop is running, and omitted when
     `archa-mcp` runs headless.
4. **Module boundaries.**
   - `IpcServer` and `IpcClient` live in `archa-api` (`crates/common/archa-api/src/ipc/`), keeping `apps/desktop` thin
     and `apps/mcp -> archa-api` compliant with rule R3 and `check-boundaries.mjs`.
   - Zero `unsafe` is used in `archa-api` (rule R11).

## Consequences

- Positive: one `archa-mcp` config works both live alongside the desktop app (including `.archa` sessions and
  `browser_*` tools) and standalone headless against the shared v2 database.
- Positive: per-data-dir pipe naming isolates tests and custom `--data-dir` profiles from the user's installed app.
- Negative: `archa-api` depends on `tokio` (`net`, `io-util`, `macros`, `rt`, `sync`, `time`), `sha2`, and on Windows
  `windows-acl` (MIT).
