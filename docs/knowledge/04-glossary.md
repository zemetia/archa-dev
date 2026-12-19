# Glossary

| Term                 | Meaning here                                                                                                                                                |
| -------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Shell**            | The Tauri app crate `apps/desktop` (Rust). Creates windows, registers commands, forwards events. Contains no domain logic.                                  |
| **UI**               | The React app in `apps/desktop/ui`. Runs inside the shell's webview.                                                                                        |
| **No `src-tauri`**   | Deliberate: Tauri's usual `src-tauri/` folder is `apps/desktop/` itself, and the UI sits one layer below it at `apps/desktop/ui/`. The shell wraps the UI.  |
| **Crate**            | A Rust package with its own `Cargo.toml`. Ours live in `crates/common/*` and `crates/tauri/*`.                                                              |
| **Workspace**        | The root `Cargo.toml` listing every crate; shares version, lints and dependency versions.                                                                   |
| **`crates/common`**  | Crates that must never depend on `tauri`. Reusable by the shell, the CLI, the MCP server and (via napi-rs) Electron.                                        |
| **`crates/tauri`**   | The only place besides `apps/desktop` allowed to depend on `tauri`. Currently `archa-tauri-browser`.                                                        |
| **`archa-api`**      | The single command layer. Desktop, CLI and MCP all call it; none of them call a domain crate directly.                                                      |
| **Command**          | A `#[tauri::command]` function the UI can `invoke`. 3-5 lines: take args, call `archa-api`, map the error.                                                  |
| **Event**            | A named message the shell `emit`s to the UI (e.g. `document:changed`). Names are a contract with `packages/platform`.                                       |
| **Capability**       | Tauri's permission file (`apps/desktop/capabilities/*.json`) listing what each window may call.                                                             |
| **Platform adapter** | `packages/platform`: one TypeScript interface for every system call (files, export, browser, notifications, updater). Electron and Tauri each implement it. |
| **Bindings**         | TypeScript types generated from Rust with ts-rs into `packages/bindings`. Never edited by hand.                                                             |
| **Feature (UI)**     | A folder `ui/src/features/<name>/` with `components/ hooks/ api/ state/` and an `index.ts` public surface.                                                  |
| **Parity test**      | A test that runs the same input through the Electron implementation and the Rust one and compares output. Required for every ported module.                 |
| **Spike**            | A short, throw-away experiment to answer a risky question (here: CDP on WebView2).                                                                          |
| **Cutover**          | The release where the last Electron build installs the Tauri app and migrates documents and settings.                                                       |
| **`ARCHA_HOME`**     | The Electron app's data directory (`~/.archadev` by default).                                                                                               |
| **`.archa`**         | The document file format: a zip plus a sibling `<name>-asset/` folder.                                                                                      |
| **Slide**            | A top-level frame shown as a thumbnail at its own ratio (not necessarily 16:9).                                                                             |
| **HTML node**        | A document node holding raw HTML/CSS, rendered in a sandboxed surface.                                                                                      |
| **CDP**              | Chrome DevTools Protocol. How the agent drives the in-app browser (click, type, screenshot).                                                                |
| **MCP**              | Model Context Protocol. How external agents call ArchaDev tools.                                                                                            |
| **napi-rs**          | Tooling to expose a Rust crate to Node. Used during transition so Electron can call ported Rust modules.                                                    |
