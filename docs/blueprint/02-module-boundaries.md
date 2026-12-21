# Module boundaries and dependency rules

These rules are enforced, not advisory. CI runs `node scripts/check-boundaries.mjs` (Rust graph and TypeScript imports),
`cargo deny check bans sources licenses` and Biome (`noRestrictedImports`). Decisions behind them:
[ADR-0002](../adr/0002-folder-layout.md), [ADR-0004](../adr/0004-mcp-as-an-app.md), [ADR-0005](../adr/0005-runtime-contracts.md).

## Rust

| #   | Rule                                                                                                                                                                                                                                                                      | Enforced by                                                                               |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| R1  | Only `apps/desktop` and `crates/tauri/*` may depend on `tauri` or `tauri-plugin-*`.                                                                                                                                                                                       | `check-boundaries.mjs` (direct + transitive), `deny.toml` `[[bans.deny]]` with `wrappers` |
| R2  | Everything except `apps/desktop` and `crates/tauri/*` stays tauri-free, and nothing but `apps/desktop` depends on `crates/tauri/*`.                                                                                                                                       | `check-boundaries.mjs`                                                                    |
| R3  | Desktop, CLI and MCP go through `archa-api`: `archa-desktop` -> `archa-api` + `archa-tauri-browser`; `archa-cli` -> `archa-api` + `archa-mcp`; `archa-mcp` -> `archa-api` only.                                                                                           | `check-boundaries.mjs` (`ALLOWED` table)                                                  |
| R4  | `apps/desktop/src/commands/*` stay thin: 3-5 lines, no loops over document data, no SQL, no file formats.                                                                                                                                                                 | code review                                                                               |
| R5  | Domain crates do not depend on each other sideways except along this DAG: `core <- models <- {export, tools, storage}`, `database <- storage`, `imaging`, `ai` standalone; `api` on top of all. `archa-tauri-browser` may use `archa-tools` (the `BrowserControl` trait). | `check-boundaries.mjs` (`ALLOWED` table, plus cycle check)                                |
| R6  | Each crate has exactly one public error type in `src/error.rs`; `lib.rs` has exports only.                                                                                                                                                                                | review                                                                                    |
| R7  | `unsafe` is forbidden (`[workspace.lints.rust] unsafe_code = "forbid"`), except in `archa-tauri-browser/src/native.rs` (R11); clippy pedantic is on, `-D warnings` in CI.                                                                                                 | CI                                                                                        |
| R8  | Crates stay **flat** (one file per concept in `src/`). When a module passes about 300 lines, split it into a subdomain folder (`foo.rs` becomes `foo/mod.rs` + parts), as `archa-export/pdf/` and `archa-storage/documents/` already are.                                 | review                                                                                    |
| R9  | One database for all front ends: they open it only through `Api::open_default()` / `open_in_dir` (data dir from `archa-storage::data_dir`). `Api::in_memory()` is for tests.                                                                                              | review, tests use private dirs                                                            |
| R10 | Agent code reaches the in-app browser only through the `BrowserControl` trait (`archa-tools`); the shell injects the Tauri implementation.                                                                                                                                | `ALLOWED` (no domain crate -> tauri-browser)                                              |
| R11 | `unsafe` appears only in `crates/tauri/archa-tauri-browser/src/native.rs`, each block with a `// SAFETY:` comment; every other crate inherits the workspace lints (ADR-0006).                                                                                             | lints, `check-boundaries.mjs`                                                             |

Dependency DAG (arrow = "depends on"):

```
apps/desktop ──► archa-api ──► archa-storage ──► archa-database
     │               │    ├──► archa-export ──► archa-models ──► archa-core
     │               │    ├──► archa-tools  ──► archa-models
     │               │    ├──► archa-imaging
     │               │    └──► archa-ai
     └──► archa-tauri-browser ──► archa-tools (BrowserControl), tauri
apps/cli ──► archa-api, archa-mcp (apps/mcp) ──► archa-api
```

## TypeScript

| #   | Rule                                                                                                                                                                             | Enforced by                                                      |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| T1  | Only `packages/platform` imports `@tauri-apps/*` or `electron` or touches `window.archa` / `__TAURI*`. Features call the system through `getPlatform()`.                         | Biome `noRestrictedImports`; `check-boundaries.mjs` (text check) |
| T2  | A feature imports another feature only via its `index.ts`. No reaching into `features/x/components/...`.                                                                         | Biome pattern; `check-boundaries.mjs` (resolves relative paths)  |
| T3  | Inside a feature: `components -> hooks -> api`, state in `state/`. Only `features/*/api/**` import `@archa/platform`.                                                            | `check-boundaries.mjs`                                           |
| T4  | Cross-boundary types come from `@archa/bindings`; never hand-written (generated files that were written by hand while no build was allowed are listed in `structure-review.md`). | review, CI bindings drift check                                  |
| T5  | `ui-kit` holds feature-agnostic components only: no feature imports, no `@archa/platform`, nothing outside `packages/ui-kit/src`.                                                | `check-boundaries.mjs`                                           |
| T6  | `packages/platform` adapters are the only code that knows `invoke(...)` / event names or the Electron preload shape.                                                             | T1                                                               |

## Permissions (least privilege)

`apps/desktop/capabilities/` has one file per webview. App commands are declared in `apps/desktop/build.rs` (`COMMANDS`)
and granted one by one (`allow-<command>`); the main webview gets only the commands and the two event calls it uses, the
in-app browser webview gets nothing. See `apps/desktop/capabilities/README.md`.

## Adding a module

1. Rust crate: copy the skeleton (`Cargo.toml`, `README.md`, `src/{lib,error}.rs`, `tests/`), add it to `[workspace.dependencies]`
   in the root `Cargo.toml`, wire it into `archa-api` only, and add its allowed edges to `ALLOWED` in
   `scripts/check-boundaries.mjs` (the script fails on a crate it does not know). Front ends go to `apps/`, domain crates to
   `crates/common/`, anything that needs `tauri` to `crates/tauri/`.
2. New command: a function in `apps/desktop/src/commands/<area>.rs`, register in `generate_handler!`, add the name to `COMMANDS` in
   `build.rs` and its `allow-...` permission to `capabilities/main.json`, add the method on `PlatformAdapter` and both adapters
   (`unsupported.ts` is the default for every host), add the feature `api/` call. Progress or change notifications are events:
   name in `apps/desktop/src/events.rs`, subscription on the adapter. Long-running work gets a caller-chosen `JobId`,
   a cancel command and progress events that carry the `job_id`.
3. New UI feature: `features/<name>/{components,hooks,api,state}/` + `index.ts`, add a route in `app/router.tsx`.
4. Update this document if a rule changes. Rules change by ADR.
