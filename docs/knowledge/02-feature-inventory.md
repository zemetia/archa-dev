# Feature inventory (from `zemetia/archa-dev` v1.9.0)

Extracted from `apps/desktop`, `apps/cli` and `packages/*` of the Electron app. "Target" is where the feature lands in
this repo. Status for every row is **not ported** unless stated.

## Desktop shell (`apps/desktop/src/main`)

| Feature                                           | Electron source                         | Target                                               |
| ------------------------------------------------- | --------------------------------------- | ---------------------------------------------------- |
| Windows, per-project windows, single instance     | `main/index.ts`                         | `apps/desktop/src/{windows,setup}.rs`                |
| Open / save / export / folder dialogs             | `ipcMain` `dialog:*`                    | `packages/platform` `files` + Tauri dialog plugin    |
| Open file / reveal in Explorer                    | `shell:open-file`, `shell:show-item`    | `files` + Tauri opener plugin                        |
| Notifications                                     | `Notification` in main                  | `notifications` + Tauri notification plugin          |
| `archadev://` protocol, `.archa` file association | `electron-builder.yml`, `installer.nsh` | `tauri.conf.json` bundle + deep-link plugin          |
| Auto-update                                       | electron-builder publish config         | `apps/desktop/src/updater.rs` (Tauri updater plugin) |
| Asset protocol (`asset:` URLs)                    | `main/assets-protocol.ts`               | Tauri custom protocol / asset scope                  |

## Core host (`packages/host`, `packages/core`, `packages/formats`)

| Feature                                                            | Notes                                            | Target                                            |
| ------------------------------------------------------------------ | ------------------------------------------------ | ------------------------------------------------- |
| Document model: nodes, ops, undo, layout, hashing                  | Single writer; ops carry `baseRevision`          | `archa-models` (schema), later `archa-core` ops   |
| `.archa` format (zip + `<name>-asset/` folder), migrations         | `formatVersion` bumps need a migration + fixture | `archa-storage` + `archa-models`                  |
| Importers (`.pen`, SVG, HTML/URL), exporters (SVG, HTML, Tailwind) | Licence-safe `.pen` path only                    | `archa-export`, importers later                   |
| Chat history, accounts/profiles, skills, memory, MCP server list   | JSON/JSONL under `~/.archadev`                   | `archa-storage` (`legacy/electron.rs` reads them) |

## Export and imaging

| Feature                                                                                                         | Electron source                     | Target                                  |
| --------------------------------------------------------------------------------------------------------------- | ----------------------------------- | --------------------------------------- |
| PDF export: load HTML once, measure images, plan (crop, downsample, JPEG/PNG), encode, print per page, optimise | `main/pdf/*`                        | `archa-export::pdf` + `archa-imaging`   |
| Image plan / format choice                                                                                      | `packages/protocol/pdf-export.ts`   | `archa-imaging::compress`               |
| Background removal (BiRefNet lite ONNX, CPU, utility process, model download on first use)                      | `main/ml-host.ts`, `main/models.ts` | `archa-imaging` (ONNX via `ort`, later) |
| Page screenshot (wide / object) of embedded web page                                                            | `main/embed-shot.ts`                | `archa-tauri-browser`                   |

## Agents and AI

| Feature                                                                                                                                | Notes                                    | Target                                            |
| -------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- | ------------------------------------------------- |
| Agent adapters (Claude Code, agy, Codex) spawned without a shell, warm sessions                                                        | `packages/agents`                        | `archa-ai::agent`                                 |
| Providers: OpenRouter and others in Settings                                                                                           | `renderer/ui/settings/ProvidersPage.tsx` | `archa-ai::providers`                             |
| MCP server tools: `get_state`, `execute` (QuickJS), `inspect`, `screenshot`, `place_svg`, `export_svg`, `say`, `browser`, `read_guide` | `packages/mcp`                           | `archa-tools` + `archa-mcp`                       |
| Accounts, keyring (Credential Manager)                                                                                                 | `packages/agents/keyring.ts`             | OS credential store crate, behind `archa-storage` |
| Orchestrate mode (lead agent dispatches others)                                                                                        | `AGENT_BRIDGE/06`                        | `archa-ai::agent`                                 |

## In-app browser

CDP over `webContents.debugger`: tabs, snapshot (text tree with refs), screenshot (viewport / full page / element),
click / hover / drag / type / press / scroll / select / upload / wait / evaluate / console / resize / raw `cdp`.
Session `persist:archa-browser`. Source: `main/browser*.ts`. Target: `crates/tauri/archa-tauri-browser`.
This is the riskiest module: see [blueprint/05-risks.md](../blueprint/05-risks.md) and [07-cdp-spike.md](../blueprint/07-cdp-spike.md).

## Renderer UI (`apps/desktop/src/renderer`)

Stays React. Moves into `apps/desktop/ui/src/features/*`:

| Electron area                                               | Feature folder        |
| ----------------------------------------------------------- | --------------------- |
| `canvas/*`, `ToolRail`, `ZoomBar`, `LayersPanel`, inspector | `features/canvas`     |
| `SlidesPanel`, `SlidesView`                                 | `features/slides`     |
| `ChatPanel`, `ChatTimeline`, `OrchestraView`                | `features/agent-chat` |
| `PdfExportPanel`, `PdfJobsStack`, export sections           | `features/export`     |
| `BrowserPanel`, `EmbedLayer`                                | `features/browser`    |
| `SettingsDialog` and pages (providers, skills, MCP, memory) | `features/settings`   |

## CLI (`apps/cli`)

`archa mcp`, `archa status`, `archa browser <action>`, `archa open <file>`. Target: `apps/cli` (Rust, clap), same
commands plus `export`, `doc inspect|validate`, `agent run`.

## Runtime data (`ARCHA_HOME`, default `~/.archadev`)

`runtime/`, `cache/models/birefnet-lite.onnx`, `chats/`, `profiles/`, `skills/`, `skills.json`, `memory/`, `mcp.json`,
`libraries/`. The cutover importer (`archa-storage::legacy::electron`) reads these; caches are not migrated.
