# ADR-0005: Runtime contracts (shared database, export jobs, browser control, capabilities, TS rules)

- Status: accepted
- Date: 2026-12-21
- Deciders: owner (Zemetia)

Decisions taken from the open points of `docs/blueprint/structure-review.md`. Each one adds or changes a rule, so it is
recorded here (rule 10 in CLAUDE.md).

## Decisions

1. **One database for every front end.** `archa-storage::data_dir` resolves the data directory: `$ARCHA_DATA_DIR`, else the
   per-OS app data folder + `ArchaDev` (`%APPDATA%\ArchaDev\v2` on Windows). Desktop, CLI (`--data-dir` overrides) and MCP all call
   `Api::open_default()`. The file is SQLite in WAL mode with a 5 s busy timeout; migrations run under an exclusive file
   lock (`archa-database::lock`, `std::fs::File::lock`, so `rust-version` is 1.89). `Api::in_memory()` stays for tests only.
2. **Rust writes exported files; no big byte arrays over IPC.** The UI asks `platform.files.saveDialog`, sends
   `ExportDocumentRequest { id, format, quality, path, job_id }`; `archa-export` writes `path` (via `.part` + rename) and
   returns `ExportOutcome { path, bytes }`. `tauri::ipc::Response` is reserved for small previews and thumbnails.
3. **Export jobs.** The caller chooses a `JobId` (so it can cancel and show progress before the command returns).
   `archa-core` provides `JobId` and `CancelToken`; `archa-api` keeps a registry (`cancel_export(job_id)`); every
   `ExportProgress` event carries `job_id`; the UI shows one progress toast per job (bottom-right stack) and the shell
   raises an OS notification on success. The export command runs off the main thread (`#[tauri::command(async)]`).
4. **Browser control by trait.** `archa-tools` defines `BrowserControl` (navigate, click, type, screenshot, read source) and
   `NoBrowser`. `archa-tauri-browser` implements it (`CdpBrowser` over a `CdpTransport`, `TauriBrowser` for the app) and the
   shell injects it with `Api::with_browser`. Agent code depends on the trait only. CLI and MCP keep `NoBrowser`
   ("not available") and never list `browser_*` tools. This adds the edge `archa-tauri-browser -> archa-tools`.
   The updater stays a shell-only module.
5. **Optional `ts` feature on `archa-core`.** `Id` and `JobId` derive ts-rs only with `features = ["ts"]`; `archa-models`,
   `archa-export`, `archa-api` switch it on. (Making those three optional too is a possible follow-up.)
6. **Least-privilege capabilities.** One capability file per webview (`main`, `browser`); app commands are declared in
   `apps/desktop/build.rs` and granted individually; `core:default` is not used; the browser webview gets nothing.
7. **TS boundaries are enforced.** Biome `noRestrictedImports` plus the TS half of `scripts/check-boundaries.mjs`.
8. **Licenses are checked.** CI runs `cargo deny check bans sources licenses` with an allow list; our crates are covered by
   the proprietary `license-file`.
9. **Crates stay flat until ~300 lines**, then split into subdomain folders (documented in 02-module-boundaries.md).

## Consequences

- Positive: one source of truth for data and progress, no Tauri in agent code, the UI cannot reach the host except via the adapter.
- Negative: more moving parts to keep in sync by hand (`COMMANDS` in build.rs vs `generate_handler!`, event names in
  `events.rs` vs `tauri.ts`); `File::lock` needs Rust 1.89; the shared `ArchaDev` folder name equals Electron's `userData`
  folder (files do not clash, see structure-review.md).
