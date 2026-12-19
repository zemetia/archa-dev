# Electron dependency map

Which feature uses which Electron API, and what replaces it. "UI call" is what `@archa/platform` exposes; the UI never
touches the replacement directly.

| Feature                                    | Electron API                                       | Tauri / Rust replacement                                        | UI call (`getPlatform()`)     | Risk                                                 |
| ------------------------------------------ | -------------------------------------------------- | --------------------------------------------------------------- | ----------------------------- | ---------------------------------------------------- |
| Window creation, per-project windows       | `BrowserWindow`                                    | `WebviewWindowBuilder` in `windows.rs`                          | (shell only)                  | low                                                  |
| Single instance, argv, open intents        | `app.requestSingleInstanceLock`, `second-instance` | `tauri-plugin-single-instance`                                  | event `open-intent`           | low                                                  |
| Preload bridge                             | `contextBridge`, `ipcRenderer`                     | `#[tauri::command]` + `invoke`, events via `emit`               | the adapter itself            | low                                                  |
| Core host process + MessagePort RPC        | `utilityProcess`, `MessageChannelMain`             | in-process `archa-api` (no separate process needed)             | `documents.*`                 | medium: undo/ops port                                |
| File dialogs, folder picker                | `dialog`                                           | `tauri-plugin-dialog`                                           | `files.*`                     | low                                                  |
| Open file / reveal in folder               | `shell.openPath`, `showItemInFolder`               | `tauri-plugin-opener`                                           | `files.openPath/showInFolder` | low                                                  |
| Notifications                              | `Notification`                                     | `tauri-plugin-notification`                                     | `notifications.notify`        | low                                                  |
| PDF export                                 | hidden `BrowserWindow` + `webContents.printToPDF`  | `archa-export::pdf` (real renderer)                             | `export.document`             | **high**: text/font fidelity must match              |
| Page screenshots                           | `webContents.capturePage`                          | WebView2 `CapturePreview` / CDP `Page.captureScreenshot`        | `browser.*`                   | medium                                               |
| Background removal                         | `utilityProcess` + `onnxruntime-node`              | `ort` crate in `archa-imaging`                                  | (api)                         | medium: model download + CPU speed                   |
| Model download with progress               | `net.fetch` + `model:progress`                     | `reqwest` + Tauri events                                        | (api)                         | low                                                  |
| In-app browser                             | `WebContentsView`, `webContents.debugger` (CDP)    | secondary webview + WebView2 `CallDevToolsProtocolMethod`       | `browser.*`                   | **very high**, see risks                             |
| Browser session persistence                | partition `persist:archa-browser`                  | WebView2 user-data dir (`BrowserProfile`)                       | (none)                        | medium: one re-login at cutover                      |
| Custom asset protocol                      | `protocol.handle`                                  | Tauri custom protocol / `convertFileSrc`                        | (ui helper)                   | low                                                  |
| Auto-update                                | electron-builder + `autoUpdater`                   | `tauri-plugin-updater` (signed manifests)                       | `updater.check`               | medium: signing keys, channel                        |
| Installer, file association, `archadev://` | electron-builder NSIS, `installer.nsh`             | Tauri NSIS bundle, `fileAssociations`, `tauri-plugin-deep-link` | (none)                        | medium: Explorer context-menu verbs need custom NSIS |
| Secrets (agent accounts)                   | Credential Manager via keytar-like module          | `keyring` crate                                                 | (api)                         | low                                                  |
| Spawning agent CLIs                        | `child_process.spawn` (no shell)                   | `tokio::process::Command` (no shell)                            | `agent.run`                   | low                                                  |
| QuickJS `execute` sandbox                  | `quickjs-emscripten`                               | `rquickjs` or keep a WASM QuickJS                               | (api)                         | medium                                               |
| Renderer (Canvas2D, React)                 | Chromium                                           | WebView2 (same engine on Windows)                               | n/a                           | low on Windows; WKWebView/WebKitGTK differ           |
| Embedded web pages on canvas (`<webview>`) | Electron webview tag                               | iframe or child webview                                         | `browser.*`                   | high                                                 |

## Platform notes

- Windows: WebView2 is Chromium, so rendering parity is close. This is the primary target.
- macOS: WKWebView has **no CDP**; agent browser control cannot work the same way there.
- Linux: WebKitGTK; same limitation as macOS. Not a target for the beta.
