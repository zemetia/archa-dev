# Stage 8 — Beta Readiness & Cutover Plan (Tauri v2)

Status: **In progress (pre-cutover)**  
Base branch: `feat/tauri-migration` (at `53ab31f`)  
Audit reference: `D:\cargo-target\qa\qa-audit-tauri-v2.md` (static audit at `53ab31f`)

This document tracks what has landed on `feat/tauri-migration`, the remaining blockers before full cutover from Electron 1.20.0, manual beta QA checks, deferred P2/P3 cleanup, and large-file refactor plans.

---

## 1. Completed & Landed on `feat/tauri-migration`

- **Stages 0–7**: Rust workspace (`crates/common/*`, `crates/tauri/archa-tauri-browser`, `apps/desktop`, `apps/cli`, `apps/mcp`), document core & SQLite storage, PDF/SVG/PNG/website export, imaging & background-remover plugin architecture, AI/agent bridge & local IPC pipe, in-app WebView2 browser with native CDP, slides frame list.
- **PR #58** (`7c6dd1b`): Built-in `skills/` copied from `main` and bundled via `apps/desktop/tauri.conf.json` (`bundle.resources`).
- **PR #59** (`53ab31f`): Gated `open_devtools` behind `#[cfg(debug_assertions)]` for release builds.
- **Prerelease `v2.0.0-rust`**: First Tauri v2 prerelease artifact tag (separate from Electron `1.20.0`).
- **Stage 8 cleanup (this branch `chore/stage8-cleanup`)**: Gated the developer-only CDP spike harness (`crates/tauri/archa-tauri-browser/src/spike/` — 1,762 lines across 12 files, plus `apps/desktop/src/spike.rs` — 34 lines) behind an opt-in `cdp-spike` Cargo feature flag (default OFF), keeping `scripts/cdp-spike.ps1` intact via `--features cdp-spike`.

### Open / Separate QA Fix Branches (verify merge state before beta tag)

Static QA audit (`qa-audit-tauri-v2.md`) identified P0/P1 findings; dedicated fix branches exist locally/remotely and should be confirmed merged into `feat/tauri-migration` before cutting the beta:

| Audit ID | Fix branch | Scope |
|---|---|---|
| F1, F2 | `origin/fix/qa-f1-f2-plugin-security` | Fail-closed plugin SHA-256 verification, lock `base_url`, validate `plugin_id` against path traversal on uninstall |
| F4, F7, F8 | `origin/fix/qa-f4-f7-f8-skills-assets-prompts` | Wire built-in skills loader (`skills.list`/`skills.read`/`read_skill`), remove unregistered `archa-asset://remote/` URLs, align agent prompts with Rust tool registry |
| F5, F6, F9 | `origin/fix/qa-f5-f6-ssrf-browser` | SSRF guards for `place_image`, DNS-rebinding protection for browser `fetch_url_bytes`, cancel disallowed `NavigationStarting` in WebView2 |

> [!NOTE]
> These correspond to the planned PR #60–#62 fixes. Confirm all three are merged on GitHub before tagging the next beta build.

---

## 2. Hard Blockers Before Full Cutover from Electron 1.20.0

Do **not** replace Electron 1.20.0 as the default download until every item below is closed:

1. **F3 (P1) — Global workspace mutex & main-thread CDP deadlock risk**
   - `with_document_tool` currently holds the global workspace mutex across slow I/O / browser capture (`import_capture_url`), while synchronous `#[tauri::command]` handlers run on the main thread and WebView2 CDP calls also require the main thread (up to 20s timeout per call).
   - Required: snapshot document state, run slow tool work outside the mutex, commit with optimistic revision check (`baseRevision`), and move heavy Tauri commands to `async` / `spawn_blocking`.
2. **Real SHA-256 checksums for `background-remover` release binaries**
   - `plugins/background-remover/plugin.json` and `crates/common/archa-api/src/plugins/manifest.rs` need real CI-generated SHA-256 hashes (and byte sizes) for `archa-bg-remove.exe`, `onnxruntime.dll`, and `DirectML.dll` so fail-closed verification works in production.
3. **Single-instance lock (F18)**
   - Add `tauri-plugin-single-instance` so a second launch focuses the existing window instead of failing to bind the IPC pipe and opening the same SQLite database concurrently.
4. **Auto-updater (F19)**
   - `apps/desktop/src/updater.rs` is still a stub returning `available: None`. Wire `tauri-plugin-updater` with signed manifests and a release/signing CI job before wide beta distribution.
5. **PR C — Full canvas renderer in Slides**
   - Slides currently exposes frame listing/thumbnails only; complete full canvas rendering parity (and decide scope of PPTX export / presenter mode).
6. **Live Windows E2E verification**
   - Run the full beta QA checklist below on a clean Windows machine (WebView2 runtime, packaged installer, non-dev data dir).

---

## 3. Manual Beta QA Checklist (Windows)

- [ ] **Open legacy documents**: Open `.archa` / `.archadev` documents created by Electron 1.20.0; verify nodes, fonts, images, and layers match.
- [ ] **Canvas editing & undo/redo**: Create, update, move, duplicate, delete nodes; verify multi-step undo/redo and persistence after restart.
- [ ] **Export PDF / SVG / Website**: Export a multi-frame document to PDF, SVG, PNG, and static Website; verify progress/cancel toasts, selectable PDF text, and sanitized HTML output.
- [ ] **Capture & in-app browser**: Navigate, click, type, screenshot, read source, and `import_capture` into canvas; confirm disallowed URL schemes are blocked and UI stays responsive during capture.
- [ ] **Built-in skills**: Open Settings → Skills; confirm bundled skills load and agent `read_skill` works without stub errors.
- [ ] **AI agent (listen + launch mode)**: Connect `archa-mcp` from CLI/agent, run a prompt that edits the open document, confirm canvas refreshes automatically after mutations.
- [ ] **Background-remover plugin**: Install plugin, verify checksum check passes, run `remove_background` on an image, uninstall cleanly (verify no stray files or path traversal).
- [ ] **Clean install & uninstall**: Install from packaged NSIS/MSI installer, launch once (creates data dir & IPC pipe), uninstall cleanly and verify no background processes remain.

---

## 4. Audit Disposition — Kept Intentionally (Not Deleted in Cleanup)

| Path | Reason kept | Planned Stage 8+ action |
|---|---|---|
| `apps/desktop/src/updater.rs` | Referenced by `apps/desktop/src/lib.rs`, `packages/platform/src/{adapter,tauri,unsupported}.ts`, and `features/settings` | Replace stub with `tauri-plugin-updater` (Blocker #4) |
| `apps/desktop/ui/src/{app,windows,features}/*` (54 files) | Target modular React shell (`index.html` still loads `/src/legacy/main.tsx`; `legacy/` has 0 imports into these dirs, while `features/settings` imports `features/bg-remove`, `app/router.tsx` imports the 6 feature panels, `windows/MainWindow.tsx` imports `ExportToasts`, and `biome.json` / docs reference them) | Progressively migrate features from `ui/src/legacy` into `features/*`, then switch `index.html` entry |
| `apps/desktop/ui/src/legacy/*` (109 files) | Active production UI entry loaded by `apps/desktop/ui/index.html` | Keep until `features/*` reaches full parity, then retire in a dedicated PR |
| `packages/legacy/*` (99 files) | Active workspace packages consumed by `ui/src/legacy` | Consolidate/retire alongside `ui/src/legacy` after cutover |
| `scripts/legacy-fixtures/gen.mjs` | Documented generator for `crates/common/archa-storage/tests/fixtures/legacy/` | Keep |

---

## 5. Deferred P2 / P3 Items & Large-File Refactor Plan

### Deferred Security / Stability (P2 / P3)
- **F10 (P2)**: Separate browser profile/cookies for agent automation vs interactive user tab.
- **F11 (P2)**: Gate `export_document`, `open_document`, `save_document`, and `list_project_files` paths through dialog-picked path allowlist; canonicalize + prefix check in `read_asset`.
- **F12 (P2)**: Sidecar plugin runner timeouts, stdout size cap, threaded stdin writer, and path scoping.
- **F13 (P2)**: Replace default `--dangerously-skip-permissions` for `agy` with explicit user setting; avoid mutating global `agy` MCP config per run.
- **F14 (P2)**: Emit `document:changed` based on revision delta rather than hardcoded tool-name whitelist.
- **F15 (P2)**: Cap agent stderr/events buffering in `runner.rs` using `drain_pipe_capped`.
- **F16 (P2)**: Bound `data:image/*` size, expand reserved IP ranges (`198.18.0.0/15`, `240.0.0.0/4`, NAT64/6to4/Teredo), and set `Proxy::none()` in `safe_fetch`.
- **F17 (P2)**: Create Windows named pipe with restricted `SECURITY_ATTRIBUTES` from creation; remove `desktop.json` on accept-loop failure.
- **F20 (P2)**: Add CI job for `plugins/background-remover` (currently outside root Cargo workspace).
- **F21 (P2)**: Enforce end-to-end deadline inside `measure_page_via_browser`.
- **F22–F29 (P3)**: Non-blocking browser wait (`control.rs`), native keyring/Windows Cred API (`vault.rs`), reject `//` protocol-relative hrefs (`html.rs`), iframe `sandbox`/`referrerpolicy`, verify Windows ACL on temp MCP config, structured logging on swallowed errors, tighten CSP.

### Structural Consolidation & Large-File Refactors
- **Duplicate URL/IP guards (S5)**: Consolidate `parse_obfuscated_ipv4` / IP checks across `archa-tools/src/url.rs`, `archa-api/src/safe_fetch.rs`, and `archa-tauri-browser/src/url.rs` into `archa-tools::url`.
- **Duplicate `import_capture` dispatch (S6)**: Remove hardcoded dispatch in `archa-api/src/api.rs` and route through registry.
- **Doc drift (S7)**: Align `features/slides/README.md` (`slidesApi.load` vs `loadDocument`) and top-level doc pointers with current Tauri layout.
- **Large files to split (S4)**:
  - `crates/common/archa-tools/src/capture.rs` (~2.8k lines) → split HTML sanitizer, node converter, and browser measurement.
  - `crates/common/archa-export/src/html.rs` (~2.4k lines) → split escaping/sanitization, CSS generation, and element emitters.
  - `crates/common/archa-export/tests/export.rs` (~2.1k lines) → split by format (PDF, SVG, HTML/website).
  - `crates/common/archa-export/src/pdf/draw.rs` (~1.5k lines) → split primitives, text, and images.
  - `crates/common/archa-ai/src/agent/runner.rs` (~1.1k lines) → split CLI adapter wiring, stream/event handling, and process lifecycle.
- **Legacy UI consolidation (S1/S2)**: Define cutover milestone to switch `apps/desktop/ui/index.html` from `src/legacy/main.tsx` to `src/app/main.tsx` once feature parity is verified, then remove `ui/src/legacy` and `packages/legacy`.
