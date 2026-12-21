# Structure review (scaffold, 2026-12-21)

Static review of the scaffold against [ADR-0002](../adr/0002-folder-layout.md), the blueprint and the three reference
projects (Yaak: generic `yaak-database` under domain storage, Tauri at the edge; Spacedrive: many small crates behind
one core API for several front ends; Clash Verge Rev: thin Rust shell plus TS UI in one workspace).

**Nothing was compiled.** No `cargo`, `tauri`, `pnpm build/test/typecheck` or `pnpm bindings` was run; everything below
comes from reading files and editing text. The earlier `2.0.0` commit hand-edited `Cargo.lock`, and it is still
unverified by a build. Treat the first real `cargo build --workspace` and `pnpm install` as the actual verification.

## What was checked

- Folder layout of `apps/`, `crates/`, `packages/`, `docs/`, root files against ADR-0002.
- The crate skeleton (`Cargo.toml`, `README.md`, `src/lib.rs` exports only, `src/error.rs`, `tests/`) in all 11 crates.
- Dependency edges from every `Cargo.toml`, compared with the intended DAG (R1-R5).
- UI: layout of all six features, imports between features, system access, source of types.
- Flows: whether each main flow exists as consistent signatures from button to crate, and whether the docs match.
- Docs vs code: crate names, paths, `src-tauri` mentions, phase numbers.
- Licensing metadata.

## Findings and fixes

| #   | Finding                                                                                                                                                           | Fix                                                                                                                                                                                                          |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1   | No license; `license = "UNLICENSED"` in Cargo, nothing in package.json (public repo, so all rights reserved by default)                                           | `LICENSE` (proprietary notice), `license-file` in `[workspace.package]` and every crate, `UNLICENSED` + `private` in all 7 package.json                                                                      |
| 2   | `deny.toml` had an `UNLICENSED` exception keyed on `archa-*`, which cargo-deny would not match for `license-file`                                                 | Removed; `[licenses.private] ignore = true` already skips our unpublished crates (all `publish = false`)                                                                                                     |
| 3   | `archa-export/src/lib.rs` held logic (`ExportFormat`, `export`), against "lib.rs exports only"                                                                    | Split into `format.rs`, `pipeline.rs`, `progress.rs`; `lib.rs` only declares and re-exports                                                                                                                  |
| 4   | `archa-core/src/lib.rs` held a constant                                                                                                                           | `constants.rs`                                                                                                                                                                                               |
| 5   | `archa-ai` used `#[path = "loop.rs"]` because `loop` is a keyword                                                                                                 | Renamed to `agent_loop.rs`, workaround removed                                                                                                                                                               |
| 6   | `archa-storage/bindings/README.md`: an empty folder whose README says it is unused                                                                                | Deleted                                                                                                                                                                                                      |
| 7   | `tempfile = "3"` repeated in two crates                                                                                                                           | One entry in `[workspace.dependencies]`                                                                                                                                                                      |
| 8   | `check-boundaries.mjs` enforced only tauri-free + front-end edges; domain DAG (R5) was "code review"                                                              | `ALLOWED` table for all 13 workspace crates + cycle check; an unknown crate fails the script                                                                                                                 |
| 9   | Export flow stopped at the command: no progress, hook unused, no toast; `create_document` did not emit the documented `document:changed`                          | Progress type + pipeline in `archa-export`, `Api::export_document_with_progress`, `export:progress` / `document:changed` events, adapter `onProgress` / `onChanged`, export feature runs and shows a `Toast` |
| 10  | Tauri `invoke` rejects with `{ code, message }`, but hooks did `e instanceof Error ? e.message : String(e)` and would print `[object Object]`                     | `PlatformError` in `@archa/platform`; the Tauri adapter converts the host error                                                                                                                              |
| 11  | A feature that needs another feature's data had no sanctioned path                                                                                                | `canvas/index.ts` exports `useSelectedDocumentId`; export imports it from `'../../canvas'` (rule T2)                                                                                                         |
| 12  | `text-red-600` raw colour in `CanvasPanel` (violates "tokens only")                                                                                               | `danger` / `success` tokens in `@archa/config/tailwind.css`                                                                                                                                                  |
| 13  | Unsupported adapter threw synchronously on event subscription, which would crash a hook in a browser tab or Electron                                              | Subscriptions on `unsupported` return a no-op unsubscribe; actions still reject loudly                                                                                                                       |
| 14  | Docs: 01 diagram placed `archa-mcp` under `archa-api` (it is above it); `archa-api` README claimed "every domain crate"; "phase 6" referenced but phases end at 5 | Corrected; new [08-flows.md](08-flows.md)                                                                                                                                                                    |

Checked and fine: folder layout matches ADR-0002; shell has `main/lib/state/setup/events/windows/updater` + `commands/`;
no `src-tauri` except explanations; every crate has README, error type and `tests/`; no domain crate depends on tauri;
no front end depends on a domain crate; no cycles; all six features have the identical
`components/ hooks/ api/ state/ index.ts README.md` shape; no feature imports another's internals; no `window.archa`,
`@tauri-apps/*` or `electron` outside `packages/platform`; package and crate names are consistent (`archa-*`, `@archa/*`).

## Actual dependency graph

Rust (from the `Cargo.toml` files; arrow = "depends on"). This is exactly the `ALLOWED` table in `scripts/check-boundaries.mjs`.

```mermaid
graph TD
  subgraph apps
    desktop["archa-desktop (apps/desktop)"]
    cli["archa-cli (apps/cli)"]
    mcp["archa-mcp (apps/mcp)"]
  end
  subgraph crates/tauri
    browser["archa-tauri-browser"]
  end
  subgraph "crates/common"
    api["archa-api"]
    storage["archa-storage"]
    export["archa-export"]
    tools["archa-tools"]
    models["archa-models"]
    database["archa-database"]
    imaging["archa-imaging"]
    ai["archa-ai"]
    core["archa-core"]
  end
  tauri(["tauri 2 + plugins"])

  desktop --> api
  desktop --> browser
  desktop --> tauri
  browser --> tauri
  browser --> tools
  cli --> api
  cli --> mcp
  mcp --> api
  api --> storage
  api --> export
  api --> tools
  api --> imaging
  api --> ai
  api --> models
  api --> core
  storage --> database
  storage --> models
  storage --> core
  export --> models
  export --> core
  tools --> models
  tools --> core
  models --> core
```

Comparison with the intended graph (02-module-boundaries.md): identical. `archa-imaging`, `archa-ai` and `archa-database`
are leaves; `archa-core` is the root; only `archa-desktop` and `archa-tauri-browser` touch `tauri`; `archa-mcp` and the CLI
reach domain code only through `archa-api`. No violations or cycles in the first review. After the owner decisions below
the graph changed in two places: `archa-mcp` moved to `apps/mcp` (no edge change) and `archa-tauri-browser` now depends on
`archa-tools` for the `BrowserControl` trait (the only edge from `crates/tauri` into `crates/common`; the reverse is forbidden).

TypeScript:

```mermaid
graph TD
  ui["apps/desktop/ui (features, app, windows)"] --> platform["@archa/platform"]
  ui --> kit["@archa/ui-kit"]
  ui --> bindings["@archa/bindings"]
  platform --> bindings
  platform -.->|only here| tauriapi["@tauri-apps/api"]
  platform -.->|only here| bridge["window.archa (Electron preload)"]
  kit --> config["@archa/config (tailwind tokens)"]
  ui --> config
```

Features inside `ui`: `app/router` imports each feature's `index.ts`; the only feature-to-feature edge is
`export → canvas` and `slides → canvas` (both via `canvas/index.ts`, through `useSelectedDocumentId`). Runtime path: `UI → platform adapter → commands/* → archa-api → domain crates`.

## Owner decisions (2026-12-21)

All twelve open points were decided and applied. Reasons live in [ADR-0004](../adr/0004-mcp-as-an-app.md) and
[ADR-0005](../adr/0005-runtime-contracts.md); the traced flows are in [08-flows.md](08-flows.md).

| #   | Point                           | Decision                                                                                                                         | Status                                                                             |
| --- | ------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| 1   | `archa-mcp` location            | Move to `apps/mcp` (front end)                                                                                                   | done; ADR-0004                                                                     |
| 2   | `archa-core` depends on `ts-rs` | Optional `ts` feature, off by default                                                                                            | done for core; `models`/`export`/`api` still use ts-rs unconditionally, see "left" |
| 3   | Hand-written bindings           | Keep, flag them, CI drift check stays                                                                                            | done; list below                                                                   |
| 4   | Export transport                | Rust writes the file; UI passes the path from `saveDialog`; result is path + size                                                | done                                                                               |
| 5   | Export job id / cancel          | `JobId`, `CancelToken`, `cancel_export`, `job_id` on progress, bottom-right toast per job, OS notification                       | done                                                                               |
| 6   | Shared data dir                 | `archa-storage::data_dir`, one DB for desktop/CLI/MCP, WAL + busy timeout, migration file lock                                   | done                                                                               |
| 7   | Browser and updater             | Updater stays in the shell; `BrowserControl` trait in `archa-tools`, implemented by `archa-tauri-browser`, injected by the shell | done; transport still `Unsupported` (spike)                                        |
| 8   | TS boundary rules               | Biome `noRestrictedImports` + TS half of `check-boundaries.mjs`                                                                  | done; the node check was run, Biome config was not                                 |
| 9   | cargo-deny licenses             | `licenses` in CI with the owner's allow list                                                                                     | done; first CI run may list a missing transitive license                           |
| 10  | Flat crates                     | Keep flat; split at ~300 lines                                                                                                   | done (rule R8, CLAUDE/GEMINI/AGENTS)                                               |
| 11  | Capabilities                    | One file per webview, exact commands, no `core:default`                                                                          | done (`main.json`, `browser.json`, `build.rs` manifest)                            |
| 12  | Slides                          | Wired to `useSelectedDocumentId`, loads through `documents.get`                                                                  | done                                                                               |

## To regenerate with `pnpm bindings` on the first allowed build

These files were written by hand to mirror ts-rs output because no build was allowed (rule 5 normally forbids editing
`packages/bindings/src/generated/`). The first `pnpm bindings` will overwrite them; the CI drift check fails if they differ:

`ExportPhase.ts`, `ExportProgress.ts` (now with `job_id`), `ExportOutcome.ts`, `ExportDocumentRequest.ts`, `JobId.ts`, and the
matching lines in `src/index.ts`.

## Not verified (nothing was compiled)

The whole scaffold, including everything below, has never been built. Highest-risk spots, in the order a first build will probably hit them:

- `Cargo.lock` was hand-edited for 2.0.0 and does not yet contain `base64`, `tempfile` in new crates, `tauri-plugin-dialog`,
  `tauri-plugin-notification`; Cargo will rewrite it. `pnpm-lock.yaml` is unchanged (no npm dependency was added on purpose).
- Rust: `File::lock` / `try_lock` (Rust 1.89, `rust-version` raised), the closure types in `export_document`
  (`events::export_progress_sink`), `#[tauri::command(async)]` with `State`, `tauri_build::AppManifest`, the
  `allow-<command>` permission names, `get_webview` on `AppHandle`, trait objects through `with_browser`.
- Config: `capabilities/*.json` use `webviews` (not `windows`) on purpose; `biome.json` rule names/shape for Biome 2.6;
  `deny.toml` license list (add what the first run reports, deliberately).
- Behaviour: the OS notification appears even when the window is focused; Tauri-side `data_dir` is the shared folder,
  not Tauri's `app_data_dir` (identifier `dev.archa.desktop.beta`), so the webview's own cache stays elsewhere.

## Owner decisions (stage 0)

All eight open points were decided and are done, except the two that are deliberately deferred:

1. **Data dir**: `%APPDATA%\ArchaDev\v2` (one constant each: `DATA_DIR_NAME`, `DATA_DIR_GENERATION`). Done.
2. **ts-rs optional** in `archa-models`, `archa-export`, `archa-api` via a `ts` feature chain; `pnpm bindings` enables it. Done.
3. **CSP stays `null` for now.** Deferred to **stage 3** (once the UI is stable): write a real CSP, tune it in a dev run,
   then switch `tauri.conf.json` `app.security.csp`. Tracked here because JSON has no comments.
4. **Notification policy**: OS notification only when the main window is not focused or the export took 10 s or more
   (`notifications::should_notify`, unit-tested). Done.
5. **Finished export toasts** auto-dismiss after 8 s (done and cancelled); failed ones stay until dismissed. Done.
6. **Standalone `archa-mcp` binary** in `apps/mcp` (`--data-dir`, `ARCHA_DATA_DIR`); `archa mcp serve` stays as an alias. Done.
7. **MCP/agent tools can be global**: `ToolScope::{Document, Global}`; `document` is required only by document tools
   (the registry adds it to their schema), `browser_*` are global. Done.
8. **Export progress granularity** stays at `load` and `finish`. Real `images`/`page` phases arrive with the real
   renderers in **stage 4**. Deferred.
