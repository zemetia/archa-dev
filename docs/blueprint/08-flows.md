# End-to-end flows

One traced example per main flow. Each step names the file and symbol, so a reader (or an agent) can follow the call
through every layer. If you rename any of these, update this page in the same change.

Layer order: `features/<name>` → `@archa/platform` → `apps/desktop/src/commands` → `archa-api` → domain crate.

## 1. Create a document (command + change event)

| #   | Layer          | Where                                                                                        |
| --- | -------------- | -------------------------------------------------------------------------------------------- |
| 1   | Button         | `features/canvas/components/CanvasPanel.tsx` "New document" → `useDocuments().create`        |
| 2   | Feature api    | `features/canvas/api/canvasApi.ts` `create` → `getPlatform().documents.create(title)`        |
| 3   | Adapter        | `packages/platform/src/tauri.ts` `documents.create` → `invoke('create_document', { title })` |
| 4   | Command (thin) | `apps/desktop/src/commands/documents.rs` `create_document`                                   |
| 5   | API            | `archa-api` `Api::create_document` → `Document::validate` (`archa-models`)                   |
| 6   | Domain         | `archa-storage` `Storage::documents().save` → SQLite (`archa-database` pool)                 |
| 7   | Event          | command calls `events::emit_document_changed` → event `document:changed` (payload: id)       |
| 8   | Back in the UI | `platform.documents.onChanged` → `useDocuments` refreshes the list                           |

Errors: `ApiError` → `CommandError { code, message }` → `PlatformError` (adapter `call()`) → `error` state in the canvas store.
`conflict` (`ApiError::Conflict`) is retryable (`isRetryableError` in `@archa/platform`): document-scoped tools run on a
snapshot *outside* the global `workspace` mutex (so slow I/O and WebView2 CDP calls never deadlock with the UI thread),
check `base_revision` on commit, and automatically retry once against a fresh snapshot before surfacing `conflict`.
All document commands in `apps/desktop/src/commands/documents.rs` use `#[tauri::command(async)]` so they never run on
the UI/main thread. `save_document` snapshots, writes to SQLite, and clears `dirty` inside the workspace lock so a
concurrent edit is never overwritten or falsely marked clean.

## 2. Export a document (save dialog, job id, file written by Rust, progress, cancel, notification)

| #   | Layer           | Where                                                                                                                                                                                                                                            |
| --- | --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1   | Button          | `features/export/components/ExportPanel.tsx` "Export…" → `useExport().run`                                                                                                                                                                       |
| 2   | Document + path | `useExport`: document id from `useSelectedDocumentId` (canvas `index.ts`); `exportApi.saveDialog` → `platform.files.saveDialog` → `invoke('save_dialog')` → `commands/files.rs` → `dialogs.rs` (native dialog; `null` = closed, nothing happens) |
| 3   | Job id          | `useExport` makes `jobId = crypto.randomUUID()` and adds a running job to `exportStore` (one toast per job)                                                                                                                                      |
| 4   | Feature api     | `exportApi.document({ id, format, quality, path, job_id })` → `getPlatform().export.document(request)`                                                                                                                                           |
| 5   | Adapter         | `packages/platform/src/tauri.ts` `export.document` → `invoke('export_document', { request })`                                                                                                                                                    |
| 6   | Command (thin)  | `apps/desktop/src/commands/export.rs` `export_document` (`#[tauri::command(async)]`: off the main thread)                                                                                                                                        |
| 7   | API             | `archa-api` `Api::export_document_to_file(&request, &mut on_progress)`: loads the document, registers the job's `CancelToken`, ends the job when done                                                                                            |
| 8   | Domain          | `archa-export` `export_to_file` → `pdf::render` / `svg::render` / `png::render` → writes `<path>.part`, renames to `<path>`                                                                                                                      |
| 9   | Progress        | each `ExportProgress { job_id, phase, done, total }` → `events::export_progress_sink` → event `export:progress`                                                                                                                                  |
| 10  | Back in the UI  | `platform.export.onProgress` → `useExportJobs` (mounted by `ExportToasts` in `MainWindow`) → the job's progress bar                                                                                                                              |
| 11  | Result          | command returns `ExportOutcome { path, bytes }` (no file bytes over IPC) → `finishJob('done', …)`; the shell calls `notifications::export_finished` (OS notification)                                                                            |

**Cancel:** the toast's Cancel → `exportApi.cancel(jobId)` → `platform.export.cancel` → `invoke('cancel_export', { jobId })` →
`Api::cancel_export` flips the job's `CancelToken`; `ExportJob::check` in the pipeline/renderers returns
`ExportError::Cancelled` (code `cancelled`), no file is left behind, the toast shows "Cancelled".
**Parallel jobs:** every event and toast is keyed by `job_id`; a second export with the same id while one runs is rejected
(`job_running`).

Today the renderers are stubs: step 8 returns `ExportError::NotImplemented("pdf")` (code `not_implemented`) after the
`load` progress event, so the toast shows that error (an empty document, which is what "New document" creates, returns
`EmptyDocument`, code `export`). No file is created in either case.

Electron today uses the transition API instead (`platform.export.pdf` / `onPdfProgress`, Chromium printing).

## 3. Agent run

`features/agent-chat` `AgentChatPanel` → `useAgentChat.send` → `agentChatApi.run` → `getPlatform().agent.run(request)` →
`invoke('run_agent')` → `commands/agent.rs` → `Api::run_agent` (policy: `archa-ai` `AgentLoop`) → today
`AiError::NotImplemented` → code `not_implemented` → shown as a `system` line in the chat.
Real flow later: `archa-ai` builds the provider request, `archa-api` executes it and the tool calls (`archa-tools`),
saving the document after each tool call; steps arrive as events carrying a `JobId` (same pattern as export; name them in
`events.rs` when the loop lands). Browser tool calls go through flow 6.

## 4. MCP tool call (external agent)

External agent → `archa-mcp` / `archa mcp serve` (`apps/mcp`, `McpServer::in_data_dir`) checks `<data_dir>/runtime/desktop.json`
and the per-user named pipe (`archa_api::ipc::IpcClient`, [ADR-0007](../adr/0007-desktop-ipc-and-mcp-proxy.md)):

- **Desktop running (pipe proxy):** `tools/list` and `tools/call` forward over the local pipe to `IpcServer` inside
  `apps/desktop`, reaching the desktop's live `Api` (active workspace, unsaved `.archa` sessions, and the injected
  `TauriBrowser` `browser_*` global tools).
- **Desktop closed (headless fallback):** falls back to an in-process `Api::open_in_dir` on the shared `archa.db`.
  `Api` has `NoBrowser` here, so `browser_*` tools are not listed.

In both modes `tools/list` returns `Api::list_tools()` (`list_documents`, `open_document`, `new_document`,
`save_document`, `get_state`, `list_frames`, plus `browser_*` over the pipe) and `tools/call` runs `Api::call_tool(doc, name, args)`.
If a document-scoped tool still hits `ApiError::Conflict` after its built-in single retry, the IPC client preserves
`ApiError::Conflict` (`apiCode: "conflict"`) and `archa-mcp` surfaces the error text with `(code: conflict, retryable)` so
agents know they can safely retry the tool call.

## 5. CLI export

`archa export doc.json --format pdf --out out.pdf` → `apps/cli/src/commands/export.rs` → `Api::parse_document` →
`Api::export_to_path` → `archa_export::export_to_file` (detached job, nobody cancels). Prints `wrote <path> (<n> bytes)`.
Errors map to exit code 1 (failed) or 2 (`not_implemented`). `archa --data-dir <dir> …` / `$ARCHA_DATA_DIR` choose the
database folder for commands that open it (`agent run`, `mcp serve`).

## 6. Agent drives the in-app browser (`BrowserControl`)

| #   | Layer             | Where                                                                                                                                                           |
| --- | ----------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | Injection (start) | `apps/desktop/src/setup.rs`: `Api::open_default()?.with_browser(Arc::new(TauriBrowser::new(app_handle)))` registers the `browser_*` tools                       |
| 2   | Agent / tool call | `archa-ai` loop (later) or MCP → `Api::call_tool` → `ToolRegistry::call("browser_navigate", …)` (`archa-tools/src/builtin/browser.rs`)                          |
| 3   | Trait             | the tool calls `ctx.browser.navigate(url)` on `dyn BrowserControl` (`archa-tools/src/browser.rs`); the agent side never sees Tauri                              |
| 4   | Implementation    | `archa-tauri-browser` `TauriBrowser` finds the webview labelled `browser` (none yet → `BrowserUnavailable`) → `CdpBrowser`                                      |
| 5   | CDP               | `CdpBrowser::click` = `Runtime.evaluate` (element centre) + `Input.dispatchMouseEvent` ×2; `screenshot` = `Page.captureScreenshot`; `read_source` = `outerHTML` |
| 6   | Transport         | `WebviewCdp::send` → WebView2 `CallDevToolsProtocolMethod`: **spike pending**, returns `Unsupported` today                                                      |

The browser webview has an empty capability (`capabilities/browser.json`): the page cannot call app commands.
`features/browser` only shows status: `platform.browser.getState` → `browser_status`.

## 7. Smaller flows

- **Slides**: `features/slides` `useSlides` → `useSelectedDocumentId` (canvas) → `slidesApi.load` → `platform.documents.get` →
  `get_document` → `archa-api` → `archa-storage`; reloads on `document:changed`.
- **Updater**: `features/settings` → `platform.updater.check` → `check_for_updates` → `apps/desktop/src/updater.rs` (shell
  only, by decision: it needs the Tauri app handle and later `tauri-plugin-updater`).
