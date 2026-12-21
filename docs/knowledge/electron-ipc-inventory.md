# Electron IPC & RPC Inventory

Inventory of every Electron preload bridge method (`window.archa`), custom protocol, and core RPC channel used by the copied `1.20.0` renderer, mapped to its stub in `packages/platform/src/legacy/`, planned Rust/Tauri target, and porting stage from [04-porting-order.md](../blueprint/04-porting-order.md).

Stage legend:
- **Stage 1**: PDF / Website export (`archa-export`)
- **Stage 2**: Image processing (`archa-imaging`)
- **Stage 3**: AI providers (`archa-ai::providers`)
- **Stage 4**: Document & file IO, dialogs, OS shell (`archa-models`, `archa-storage`, Tauri dialog/opener plugins)
- **Stage 5**: Updater (`apps/desktop/src/updater.rs`, `tauri-plugin-updater`)
- **Stage 6**: Agent loop, chat, skills, memory, MCP (`archa-ai::agent`, `archa-tools`, `apps/mcp`)
- **Stage 7**: Background removal ONNX (`archa-imaging` + `ort`)
- **Stage 8**: Browser control & web embeds (`archa-tauri-browser`)

## Preload Bridge (`window.archa` → `getPlatform().archa`)

| Preload API / Channel | UI Caller(s) | Stub Behavior (`stub-bridge.ts`) | Planned Tauri Command / Event | Stage |
| --- | --- | --- | --- | --- |
| `connectCore()` (was `core-port` `MessagePort`) | `lib/store.ts` | Returns in-memory `createStubCore()` (`CoreTransport`) | `archa-api` Tauri commands + events | 4 |
| `platform` | `lib/store.ts` | `'win32'` | `PlatformAdapter.kind` / OS info | 4 |
| `showOpenDialog()` (`dialog:open`) | `lib/store.ts` | Logs once, returns `null` (cancelled) | `files.openDialog` (`tauri-plugin-dialog`) | 4 |
| `showSaveDialog(suggested)` (`dialog:save`) | `lib/store.ts` | Logs once, returns `null` (cancelled) | `save_dialog` (`tauri-plugin-dialog`) | 4 |
| `showExportDialog(suggested, ext)` (`dialog:export`) | `lib/store.ts`, `lib/pdf-export.ts` | Logs once, returns `null` (cancelled) | `export_dialog` (`tauri-plugin-dialog`) | 1 |
| `pickFolder(title)` (`dialog:folder`) | `lib/store.ts`, `lib/website-export.ts`, `ui/settings/SkillsPage.tsx` | Logs once, returns `null` (cancelled) | `files.pickFolder` (`tauri-plugin-dialog`) | 4 |
| `openFile(path)` (`shell:open-file`) | `ui/PdfJobsStack.tsx` | Logs once, returns `"not available yet (stage 4)"` | `files.openPath` (`tauri-plugin-opener`) | 4 |
| `showInFolder(path)` (`shell:show-item`) | `ui/PdfJobsStack.tsx` | Logs once, resolves `void` | `files.showInFolder` (`tauri-plugin-opener`) | 4 |
| `openFolder(path)` (`shell:open-path`) | `ui/ProjectMenu.tsx`, `ui/settings/kit.tsx` | Logs once, returns `"not available yet (stage 4)"` | `files.openPath` (`tauri-plugin-opener`) | 4 |
| `openHtml(path)` (`shell:open-html`) | `ui/PdfJobsStack.tsx` | Logs once, returns `"not available yet (stage 1)"` | `tauri-plugin-opener` | 1 |
| `exportPdf(args)` (`export:pdf`) | `lib/pdf-export.ts` | Logs once, returns `{ error: "... (stage 1)" }` | `export_document` (`archa-export::pdf`) | 1 |
| `cancelPdf(jobId)` (`export:pdf-cancel`) | `lib/pdf-export.ts` | Logs once | `cancel_export` | 1 |
| `onPdfProgress(cb)` (`export:pdf-progress`) | `lib/pdf-export.ts` | No-op unsubscribe | `export:progress` event | 1 |
| `exportWebsite(job)` (`export:website`) | `lib/website-export.ts` | Logs once, returns `{ error: "... (stage 1)" }` | `export_document` (`archa-export`) | 1 |
| `websitePreviewDir(name)` (`export:website-preview-dir`) | `lib/website-export.ts` | Logs once, rejects `NotAvailableYetError(..., 1)` | `website_preview_dir` command | 1 |
| `cancelWebsite(jobId)` (`export:website-cancel`) | `lib/website-export.ts` | Logs once | `cancel_export` | 1 |
| `onWebsiteProgress(cb)` (`export:website-progress`) | `lib/website-export.ts` | No-op unsubscribe | `export:progress` event | 1 |
| `embedScreenshot(id, mode)` (`embed:screenshot`) | `canvas/EmbedLayer.tsx` | Logs once, returns `{ error: "... (stage 8)" }` | `browser_snapshot` (`archa-tauri-browser`) | 8 |
| `segment(rgb)` (`ml:segment`) | `lib/removeBackground.ts` | Logs once, returns `{ error: "... (stage 7)" }` | `remove_background` (`archa-imaging` + `ort`) | 7 |
| `onModelProgress(cb)` (`model:progress`) | `lib/removeBackground.ts` | No-op unsubscribe | `model:progress` event | 7 |
| `update.getState()` (`update:state`) | `lib/updates.ts` | Returns `{ status: 'disabled', currentVersion: '2.0.0', reason: '... (stage 5)' }` | `updater::get_state` | 5 |
| `update.check()` (`update:check`) | `lib/updates.ts` | Logs once, returns disabled state | `check_for_updates` (`updater.rs`) | 5 |
| `update.install(force)` (`update:install`) | `lib/updates.ts` | Logs once, returns `{ installed: false, blocked: [] }` | `install_update` (`updater.rs`) | 5 |
| `update.onProbe(cb)` (`update:probe`) | `lib/updates.ts` | No-op unsubscribe | `update:probe` event | 5 |
| `update.onState(cb)` (`update:state`) | `lib/updates.ts` | No-op unsubscribe | `update:state` event | 5 |
| `windowContext()` (`window:context`) | `lib/store.ts` | Returns `{ project: null }` | `window_context` (`windows.rs`) | 4 |
| `openProject(path?)` (`window:open-project`) | `lib/store.ts` | Logs once, returns `null` | `open_project` (`windows.rs`) | 4 |
| `onOpenIntent(cb)` (`open-intent`) | `lib/store.ts` | No-op | `open-intent` (`tauri-plugin-single-instance`) | 4 |
| `browser.setBounds(r)` (`browser:bounds`) | `ui/BrowserPanel.tsx` | No-op | `browser_set_bounds` | 8 |
| `browser.getState()` (`browser:state`) | `ui/BrowserPanel.tsx` | Returns empty `BrowserState` | `browser_status` | 8 |
| `browser.ui(action, arg)` (`browser:ui`) | `ui/BrowserPanel.tsx` | Logs once, returns `"browser.ui is not available yet (stage 8)"` | `browser_navigate` / `browser_ui` | 8 |
| `browser.onState(cb)` (`browser:state`) | `ui/BrowserPanel.tsx` | No-op unsubscribe | `browser:state` event | 8 |
| `browser.onReveal(cb)` (`browser:reveal`) | `ui/BrowserPanel.tsx` | No-op unsubscribe | `browser:reveal` event | 8 |
| `browser.onToggle(cb)` (`browser:toggle`) | `ui/BrowserPanel.tsx` | No-op unsubscribe | `browser:toggle` event | 8 |

## Renderer RPC Methods (`RpcClient` → `createStubCore()`)

| RPC Method Group | UI Caller(s) | Stub Behavior (`stub-core.ts`) | Planned Rust Command (`archa-api`) | Stage |
| --- | --- | --- | --- | --- |
| `workspace.restore`, `workspace.list`, `doc.new`, `doc.rename`, `doc.close`, `doc.snapshot`, `doc.apply`, `doc.undo`, `doc.redo`, `selection.set`, `render.respond` | `lib/store.ts`, `canvas/*`, `ui/*` | Full in-memory `ArchaDocument` + `applyOps` undo/redo so canvas/layers/slides/inspector work interactively | `list_documents`, `create_document`, `get_document`, `delete_document`, document ops commands | 4 |
| `doc.open`, `doc.save`, `project.files`, `library.*`, `icons.custom.*` | `lib/store.ts`, `ui/ProjectMenu.tsx`, `ui/LibraryPanel.tsx`, `ui/AssetsPanel.tsx` | Read lists return `[]`; mutations/file IO reject `not available yet (stage 4)` | `archa-storage` commands | 4 |
| `app.info`, `settings.get`, `settings.set` | `lib/store.ts`, `ui/settings/*` | Returns stub `AppInfo` (`2.0.0`) & in-memory `AppSettings` | `get_settings`, `update_settings`, `app_info` | 4 |
| `export.save`, `export.code`, `export.pdfSource`, `export.pdfEstimate`, `export.websiteSource` | `lib/store.ts`, `lib/pdf-export.ts`, `lib/website-export.ts`, `ui/inspector/PdfExportPanel.tsx` | Rejects `not available yet (stage 1 / 4)` | `export_document` (`archa-export`) | 1 / 4 |
| `providers.*`, `ai.*` | `ui/settings/ModelsPage.tsx`, `lib/store.ts` | `providers.overview` returns unconfigured OpenRouter slot; actions reject `(stage 3)` | `archa-ai::providers` commands | 3 |
| `accounts.*`, `agents.*`, `activity.list`, `chat.*`, `skills.*`, `memory.*`, `mcp.*`, `orchestra.*` | `ui/ChatPanel.tsx`, `ui/HistoryPanel.tsx`, `ui/OrchestraView.tsx`, `ui/settings/*` | List/overview calls return empty stub lists/CLIs; actions reject `(stage 6)` | `run_agent`, `archa-ai::agent`, `archa-tools`, `archa-mcp` | 6 |

## Electron-Only Renderer Mechanisms

| Mechanism | Where in Legacy UI | Notes | Stage |
| --- | --- | --- | --- |
| `archa-asset://` custom protocol | `lib/asset-urls.ts` | Passes through `data:`/`blob:`/`asset:` unchanged when `dataDir`/`assetDir` are empty; will map to Tauri custom protocol / `convertFileSrc` | 4 |
| `<webview partition="persist:archa-embed">` | `canvas/EmbedLayer.tsx` | WebView2 renders `<webview>` as an inert unknown HTML tag; `embedScreenshot` guards `el.getWebContentsId?.() ?? 0` and returns stage 8 stub error | 8 |
