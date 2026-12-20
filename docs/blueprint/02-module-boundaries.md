# Module boundaries and dependency rules

These rules are enforced, not advisory. CI runs `node scripts/check-boundaries.mjs` and `cargo deny check bans`.

## Rust

| #   | Rule                                                                                                                                                                                         | Enforced by                                                                               |
| --- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| R1  | Only `apps/desktop` and `crates/tauri/*` may depend on `tauri` or `tauri-plugin-*`.                                                                                                          | `check-boundaries.mjs` (direct + transitive), `deny.toml` `[[bans.deny]]` with `wrappers` |
| R2  | `crates/common/*` must not depend on `crates/tauri/*`.                                                                                                                                       | `check-boundaries.mjs`                                                                    |
| R3  | Desktop, CLI and MCP go through `archa-api`. `archa-desktop` may depend on `archa-api` + `archa-tauri-browser`; `archa-cli` on `archa-api` + `archa-mcp`; `archa-mcp` on `archa-api` only.   | `check-boundaries.mjs` (`ALLOWED` table)                                                  |
| R4  | `apps/desktop/src/commands/*` stay thin: 3-5 lines, no loops over document data, no SQL, no file formats.                                                                                    | code review                                                                               |
| R5  | Domain crates do not depend on each other sideways except along this DAG: `core ← models ← {export, tools, storage}`, `database ← storage`, `imaging`, `ai` standalone; `api` on top of all. | `check-boundaries.mjs` (`ALLOWED` table, plus cycle check)                                |
| R6  | Each crate has exactly one public error type in `src/error.rs`; `lib.rs` has exports only.                                                                                                   | review                                                                                    |
| R7  | `unsafe` is forbidden (`[workspace.lints.rust] unsafe_code = "forbid"`); clippy pedantic is on, `-D warnings` in CI.                                                                         | CI                                                                                        |

Dependency DAG (arrow = "depends on"):

```
apps/desktop ──► archa-api ──► archa-storage ──► archa-database
     │               │    ├──► archa-export ──► archa-models ──► archa-core
     │               │    ├──► archa-tools  ──► archa-models
     │               │    ├──► archa-imaging
     │               │    └──► archa-ai
     └──► archa-tauri-browser ──► tauri
apps/cli ──► archa-api, archa-mcp ──► archa-api
```

## TypeScript

| #   | Rule                                                                                                                                                               |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| T1  | Features call the system only through `getPlatform()` from `@archa/platform`. No `window.archa`, `@tauri-apps/*` or `electron` imports in `ui/src/**` or `ui-kit`. |
| T2  | A feature imports another feature only via its `index.ts`. No reaching into `features/x/components/...`.                                                           |
| T3  | Inside a feature: `components → hooks → api`, state in `state/`. `api/` is the only layer that calls the platform.                                                 |
| T4  | Cross-boundary types come from `@archa/bindings`; never hand-written.                                                                                              |
| T5  | `ui-kit` holds feature-agnostic components only and has no feature imports.                                                                                        |
| T6  | `packages/platform` adapters are the only code that knows `invoke(...)` names or the Electron preload shape.                                                       |

## Adding a module

1. Rust crate: copy the skeleton (`Cargo.toml`, `README.md`, `src/{lib,error}.rs`, `tests/`), add it to `[workspace.dependencies]`
   in the root `Cargo.toml`, wire it into `archa-api` only, and add its allowed edges to `ALLOWED` in
   `scripts/check-boundaries.mjs` (the script fails on a crate it does not know).
2. New command: a function in `apps/desktop/src/commands/<area>.rs`, register in `generate_handler!`, add the method on
   `PlatformAdapter` and both adapters (`unsupported.ts` is the default for every host), add the feature `api/` call.
   Progress or change notifications are events: name in `apps/desktop/src/events.rs`, subscription on the adapter.
3. New UI feature: `features/<name>/{components,hooks,api,state}/` + `index.ts`, add a route in `app/router.tsx`.
4. Update this document if a rule changes. Rules change by ADR.
