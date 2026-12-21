# Architecture

## Layers

```
┌──────────────────────────────────────────────────────────────┐
│ UI   apps/desktop/ui         React 19 + Vite + TS            │
│      features/<name>/{components,hooks,api,state}            │
│      └─ api/ → @archa/platform  (PlatformAdapter)            │
└──────────────┬───────────────────────────────────────────────┘
               │ invoke(command) / events        (Electron adapter today)
┌──────────────▼───────────────────────────────────────────────┐
│ Shell apps/desktop           Tauri 2, Rust, THIN             │
│      commands/ events.rs windows.rs setup.rs updater.rs      │
└──────────────┬──────────────────────────┬────────────────────┘
               │                          │
┌──────────────▼──────────────┐  ┌────────▼───────────────────┐
│ archa-api  (the ONE layer)  │  │ crates/tauri/              │
│ used by shell, CLI and MCP  │  │   archa-tauri-browser      │
└──────────────┬──────────────┘  └────────────────────────────┘
               │
┌──────────────▼───────────────────────────────────────────────┐
│ domain crates in crates/common (no tauri):                    │
│  archa-core  archa-models  archa-database  archa-storage      │
│  archa-export  archa-imaging  archa-ai  archa-tools           │
└───────────────────────────────────────────────────────────────┘
```

`apps/cli` (binary `archa`) and `apps/mcp` (`archa-mcp`) sit beside the shell, at the same level: they call `archa-api` and nothing
deeper. `archa-mcp` lives in `apps/mcp` ([ADR-0004](../adr/0004-mcp-as-an-app.md)); `archa-cli` uses it for `archa mcp serve`. The exact crate-to-crate edges are drawn in [structure-review.md](structure-review.md) and enforced by
`scripts/check-boundaries.mjs` (`ALLOWED` table).

## Why this layout

- **Shell wraps UI, no `src-tauri/`.** The shell is `apps/desktop/`; the UI is `apps/desktop/ui/`. The Tauri CLI finds
  `tauri.conf.json` in `apps/desktop`; `beforeDevCommand` / `beforeBuildCommand` use `pnpm --filter @archa/desktop-ui` (the Tauri CLI runs them from the UI folder, so a path-based `--dir` would break). If the UI must move,
  change `frontendDist`, `devUrl`, the two commands and the path in `pnpm-workspace.yaml`. Nothing else. See [ADR-0002](../adr/0002-folder-layout.md).
- **Domain in crates, not the shell.** The same crate runs in the Tauri shell, the CLI, the MCP server and, during the
  transition, inside Electron via napi-rs.
- **One API layer** means a feature exists once; the three front ends cannot drift.

## Crates

| Crate                 | Where           | Responsibility                                                                                                                                            |
| --------------------- | --------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `archa-core`          | `crates/common` | `Id`, `JobId`, `CancelToken`, base `Error`, app constants. Depends on nothing internal. ts-rs only with the `ts` feature.                                 |
| `archa-models`        | `crates/common` | Document schema: `Document`, `Node`, `NodeKind` (frame, shapes, text, image, HTML node), `Slide`, validation. Source of generated TS types.               |
| `archa-database`      | `crates/common` | Generic SQLite plumbing: r2d2 pool (WAL, busy timeout), forward-only migrations (`user_version`), transactions, `Entity` trait, cross-process `FileLock`. |
| `archa-storage`       | `crates/common` | Domain persistence: documents, settings, `legacy/electron.rs`, and the shared data dir (`data_dir`). Owns `migrations/*.sql`.                             |
| `archa-export`        | `crates/common` | PDF, SVG, PNG renderers, quality presets, export jobs (progress, cancel) that write the file themselves.                                                  |
| `archa-imaging`       | `crates/common` | Pixel work on RGBA buffers: chroma key, resize planning, format choice. No IO.                                                                            |
| `archa-ai`            | `crates/common` | Providers (OpenRouter first; builds requests, transport injected), agent loop policy and plan.                                                            |
| `archa-tools`         | `crates/common` | Tool registry exposed to the agent and MCP; the `BrowserControl` trait and the opt-in `browser_*` tools.                                                  |
| `archa-api`           | `crates/common` | `Api` facade (opens the shared database, runs jobs, injects the browser, hosts local `ipc` pipe), `ApiError` with stable `code()`, DTOs. |
| `archa-mcp`           | `apps/mcp`      | Front end: JSON-RPC over stdio; proxies to desktop `ipc` pipe when running, else headless `archa-api` ([ADR-0004](../adr/0004-mcp-as-an-app.md), [ADR-0007](../adr/0007-desktop-ipc-and-mcp-proxy.md)). |
| `archa-cli`           | `apps/cli`      | Front end: the `archa` binary.                                                                                                                            |
| `archa-desktop`       | `apps/desktop`  | Front end: the Tauri shell (commands, events, dialogs, notifications, capabilities).                                                                      |
| `archa-tauri-browser` | `crates/tauri`  | Webview with persistent profile, CDP builders and transport, and the `BrowserControl` implementation (`CdpBrowser`, `TauriBrowser`).                      |

Every crate: `Cargo.toml`, `README.md`, `src/lib.rs` (exports only), `src/error.rs` (one error type), `tests/`.

## Data flow examples

Every main flow, traced layer by layer with file names, is in [08-flows.md](08-flows.md): create document, export (with
progress), agent run, MCP tool call, CLI export. Short form of "create document":

UI `canvasApi.create` → `getPlatform().documents.create` → (Tauri adapter) `invoke('create_document')` →
`commands::documents::create_document` → `Api::create_document` → `Document::validate` → `Storage::documents().save` →
SQLite. The command then emits `document:changed`, which the canvas hook turns into a list refresh.

## Errors

Each crate has its own `thiserror` enum. `ApiError` wraps them all and exposes `code()` (`model`, `storage`, `export`,
`not_implemented`, ...). The shell serialises it as `{ code, message }` (`CommandError`); the Tauri platform adapter turns
that into a `PlatformError` (an `Error` with `.code`); the CLI maps it to exit codes (1 failed, 2 not implemented).

## Types across the boundary

`#[derive(TS)] #[ts(export)]` on Rust types generates `packages/bindings/src/generated/*.ts` (`pnpm bindings`). Generated
files are committed; CI regenerates and fails on drift.

## Storage

SQLite via `rusqlite` (bundled), WAL, forward-only migrations. Documents are stored as JSON bodies with a `format_version`.
Bumping `FORMAT_VERSION` requires a migration and a fixture in `archa-storage/tests/fixtures/`.

One database for every front end: `archa-storage::data_dir` resolves the folder (`$ARCHA_DATA_DIR`, else `%APPDATA%\ArchaDev\v2` or the
per-OS equivalent; the CLI also takes `--data-dir`), and desktop, CLI and MCP open `archa.db` in it through
`Api::open_default()`. WAL plus a 5 s busy timeout let them run at once; migrations run under a file lock
(`archa-database::lock`). Tests use `Api::in_memory()` or a temp dir, never the real folder.
