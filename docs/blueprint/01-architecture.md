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

`apps/cli` (binary `archa`) and `archa-mcp` sit beside the shell, at the same level: they call `archa-api` and nothing
deeper. `archa-mcp` lives in `crates/common` (it has no tauri) but is a front end, not a domain crate; `archa-cli` uses it
for `archa mcp serve`. The exact crate-to-crate edges are drawn in [structure-review.md](structure-review.md) and enforced by
`scripts/check-boundaries.mjs` (`ALLOWED` table).

## Why this layout

- **Shell wraps UI, no `src-tauri/`.** The shell is `apps/desktop/`; the UI is `apps/desktop/ui/`. The Tauri CLI finds
  `tauri.conf.json` in `apps/desktop`; `beforeDevCommand` / `beforeBuildCommand` use `pnpm --filter @archa/desktop-ui` (the Tauri CLI runs them from the UI folder, so a path-based `--dir` would break). If the UI must move,
  change `frontendDist`, `devUrl`, the two commands and the path in `pnpm-workspace.yaml`. Nothing else. See [ADR-0002](../adr/0002-folder-layout.md).
- **Domain in crates, not the shell.** The same crate runs in the Tauri shell, the CLI, the MCP server and, during the
  transition, inside Electron via napi-rs.
- **One API layer** means a feature exists once; the three front ends cannot drift.

## Crates

| Crate                 | Responsibility                                                                                                                              |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| `archa-core`          | `Id`, base `Error`, app constants. Depends on nothing internal.                                                                             |
| `archa-models`        | Document schema: `Document`, `Node`, `NodeKind` (frame, shapes, text, image, HTML node), `Slide`, validation. Source of generated TS types. |
| `archa-database`      | Generic SQLite plumbing: r2d2 pool, forward-only migrations (`user_version`), transactions, `Entity` trait. No domain.                      |
| `archa-storage`       | Domain persistence on top: documents, settings, `legacy/electron.rs`. Owns `migrations/*.sql`.                                              |
| `archa-export`        | PDF, SVG, PNG renderers and quality presets.                                                                                                |
| `archa-imaging`       | Pixel work on RGBA buffers: chroma key, resize planning, format choice. No IO.                                                              |
| `archa-ai`            | Providers (OpenRouter first; builds requests, transport injected), agent loop policy and plan.                                              |
| `archa-tools`         | Tool registry exposed to the agent and MCP.                                                                                                 |
| `archa-mcp`           | JSON-RPC over stdio, forwards `tools/*` to `archa-api`.                                                                                     |
| `archa-api`           | `Api` facade, `ApiError` with stable `code()`, DTOs.                                                                                        |
| `archa-tauri-browser` | Webview with persistent profile, CDP command builders and transport.                                                                        |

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
