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

| #   | Finding                                                                                                              | Fix                                                                                                     |
| --- | -------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| 1   | No license; `license = "UNLICENSED"` in Cargo, nothing in package.json (public repo, so all rights reserved by default) | `LICENSE` (proprietary notice), `license-file` in `[workspace.package]` and every crate, `UNLICENSED` + `private` in all 7 package.json |
| 2   | `deny.toml` had an `UNLICENSED` exception keyed on `archa-*`, which cargo-deny would not match for `license-file`      | Removed; `[licenses.private] ignore = true` already skips our unpublished crates (all `publish = false`) |
| 3   | `archa-export/src/lib.rs` held logic (`ExportFormat`, `export`), against "lib.rs exports only"                       | Split into `format.rs`, `pipeline.rs`, `progress.rs`; `lib.rs` only declares and re-exports            |
| 4   | `archa-core/src/lib.rs` held a constant                                                                              | `constants.rs`                                                                                          |
| 5   | `archa-ai` used `#[path = "loop.rs"]` because `loop` is a keyword                                                    | Renamed to `agent_loop.rs`, workaround removed                                                          |
| 6   | `archa-storage/bindings/README.md`: an empty folder whose README says it is unused                                    | Deleted                                                                                                 |
| 7   | `tempfile = "3"` repeated in two crates                                                                              | One entry in `[workspace.dependencies]`                                                                 |
| 8   | `check-boundaries.mjs` enforced only tauri-free + front-end edges; domain DAG (R5) was "code review"                 | `ALLOWED` table for all 13 workspace crates + cycle check; an unknown crate fails the script            |
| 9   | Export flow stopped at the command: no progress, hook unused, no toast; `create_document` did not emit the documented `document:changed` | Progress type + pipeline in `archa-export`, `Api::export_document_with_progress`, `export:progress` / `document:changed` events, adapter `onProgress` / `onChanged`, export feature runs and shows a `Toast` |
| 10  | Tauri `invoke` rejects with `{ code, message }`, but hooks did `e instanceof Error ? e.message : String(e)` and would print `[object Object]` | `PlatformError` in `@archa/platform`; the Tauri adapter converts the host error                         |
| 11  | A feature that needs another feature's data had no sanctioned path                                                   | `canvas/index.ts` exports `useSelectedDocumentId`; export imports it from `'../../canvas'` (rule T2)    |
| 12  | `text-red-600` raw colour in `CanvasPanel` (violates "tokens only")                                                  | `danger` / `success` tokens in `@archa/config/tailwind.css`                                             |
| 13  | Unsupported adapter threw synchronously on event subscription, which would crash a hook in a browser tab or Electron | Subscriptions on `unsupported` return a no-op unsubscribe; actions still reject loudly                  |
| 14  | Docs: 01 diagram placed `archa-mcp` under `archa-api` (it is above it); `archa-api` README claimed "every domain crate"; "phase 6" referenced but phases end at 5 | Corrected; new [08-flows.md](08-flows.md)                                                               |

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
  end
  subgraph crates/tauri
    browser["archa-tauri-browser"]
  end
  subgraph "crates/common"
    mcp["archa-mcp (front end)"]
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
  tauri(["tauri 2"])

  desktop --> api
  desktop --> browser
  desktop --> tauri
  browser --> tauri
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
reach domain code only through `archa-api`. No violations or cycles found, so no Cargo.toml edges were changed.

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
`export → canvas` (via `canvas/index.ts`). Runtime path: `UI → platform adapter → commands/* → archa-api → domain crates`.

## For the owner to decide

1. **`archa-mcp` location.** It sits in `crates/common` but is a front end (depends on `archa-api`). Kept, because moving it
   needs an ADR; the `ALLOWED` table already treats it as one. Alternative: `crates/front/archa-mcp` or `apps/mcp`.
2. **`archa-core` depends on `ts-rs`** (because `Id` derives `TS`). Fine for now; a `ts` cargo feature would keep the
   root crate lighter for napi-rs builds.
3. **Bindings are partly hand-written.** `ExportPhase.ts`, `ExportProgress.ts` and two barrel lines were written by hand to
   mirror ts-rs output (rule 5 normally forbids editing `generated/`). Run `pnpm bindings` once; CI's drift check fails
   if they differ.
4. **Export transport.** `export_document` returns `Vec<u8>` (a JSON number array over IPC): fine for stubs, not for real
   PDFs. Before the PDF port: write to a path chosen with `files.saveDialog`, or return `tauri::ipc::Response`.
5. **Export progress has no job id and no cancel** (Electron has `jobId` and `cancelPdf`). Needed once two exports can run
   at once or a PDF takes long.
6. **CLI uses `Api::in_memory()`** for `agent run` and `mcp serve`, so it never sees the desktop's documents. Needs a shared
   "default data dir" decision (and a lock story for one SQLite file used by two processes).
7. **Shell bypasses `archa-api` for updater and browser** (they need the Tauri handle). Documented in 08-flows.md; say if you
   want even these behind `archa-api` traits.
8. **TS boundary rules are not machine-checked** (T1 no `window.archa`/`@tauri-apps`, T2 feature imports). Proposal: a
   small grep step in `check-boundaries.mjs` or Biome `noRestrictedImports`. Not added, since you asked for no extras.
9. **cargo-deny** CI runs `bans sources` only, so third-party licenses are not checked although `deny.toml` has an allow
   list. Add `licenses` when you want the check (it may need allow-list additions after the first run).
10. **Flat crates.** `archa-models`, `archa-imaging` have flat files rather than subdomain folders; fine at this size, split
    when a module passes roughly 300 lines.
11. **Capabilities.** `capabilities/default.json` has only `core:default`, which should cover listening to the two app events;
    not verified without running the app.
12. **Slides feature** only reads slides from its own store and nothing sets them; it needs the canvas selection to load a
    document (use `useSelectedDocumentId` the same way as export) when slides are ported.
