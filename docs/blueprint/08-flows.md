# End-to-end flows

One traced example per main flow. Each step names the file and symbol, so a reader (or an agent) can follow the call
through every layer. If you rename any of these, update this page in the same change.

Layer order: `features/<name>` → `@archa/platform` → `apps/desktop/src/commands` → `archa-api` → domain crate.

## 1. Create a document (command + change event)

| #   | Layer             | Where                                                                               |
| --- | ----------------- | ----------------------------------------------------------------------------------- |
| 1   | Button            | `features/canvas/components/CanvasPanel.tsx` "New document" → `useDocuments().create` |
| 2   | Feature api       | `features/canvas/api/canvasApi.ts` `create` → `getPlatform().documents.create(title)` |
| 3   | Adapter           | `packages/platform/src/tauri.ts` `documents.create` → `invoke('create_document', { title })` |
| 4   | Command (thin)    | `apps/desktop/src/commands/documents.rs` `create_document`                          |
| 5   | API               | `archa-api` `Api::create_document` → `Document::validate` (`archa-models`)          |
| 6   | Domain            | `archa-storage` `Storage::documents().save` → SQLite (`archa-database` pool)        |
| 7   | Event             | command calls `events::emit_document_changed` → event `document:changed` (payload: id) |
| 8   | Back in the UI    | `platform.documents.onChanged` → `useDocuments` refreshes the list                  |

Errors: `ApiError` → `CommandError { code, message }` → `PlatformError` (adapter `call()`) → `error` state in the canvas store.

## 2. Export a document (command + progress events + toast)

| #   | Layer             | Where                                                                                           |
| --- | ----------------- | ----------------------------------------------------------------------------------------------- |
| 1   | Button            | `features/export/components/ExportPanel.tsx` "Export" → `useExport().run`                       |
| 2   | Hook              | `features/export/hooks/useExport.ts`: document id from `useSelectedDocumentId` (canvas `index.ts`), format/quality from `exportStore` |
| 3   | Feature api       | `features/export/api/exportApi.ts` `document` → `getPlatform().export.document(id, format, quality)` |
| 4   | Adapter           | `packages/platform/src/tauri.ts` `export.document` → `invoke('export_document', …)`             |
| 5   | Command (thin)    | `apps/desktop/src/commands/export.rs` `export_document`                                         |
| 6   | API               | `archa-api` `Api::export_document_with_progress` → loads the document from `archa-storage`      |
| 7   | Domain            | `archa-export` `export_with_progress` → `pdf::render` / `svg::render` / `png::render`           |
| 8   | Progress          | `ExportProgress { phase, done, total }` callback → `events::emit_export_progress` → event `export:progress` |
| 9   | Back in the UI    | `platform.export.onProgress` → `exportStore.progress` (shown as "page 2/5")                     |
| 10  | Result            | `invoke` resolves with bytes (or rejects with `PlatformError`) → `exportStore.finish` → `Toast` from `@archa/ui-kit` |

Today the renderers are stubs: step 7 returns `ExportError::NotImplemented("pdf")` (code `not_implemented`) after the
`load` progress event, so the toast shows that error (an empty document, which is what "New document" creates, returns `EmptyDocument`, code `export`). Saving the bytes to disk (`platform.files.saveDialog`) is the next
step once a renderer exists; until then the toast reports only the byte count.

Electron today uses the transition API instead (`platform.export.pdf` / `onPdfProgress`, Chromium printing).

## 3. Agent run

`features/agent-chat` `AgentChatPanel` → `useAgentChat.send` → `agentChatApi.run` → `getPlatform().agent.run(request)` →
`invoke('run_agent')` → `commands/agent.rs` → `Api::run_agent` (policy: `archa-ai` `AgentLoop`) → today
`AiError::NotImplemented` → code `not_implemented` → shown as a `system` line in the chat.
Real flow later: `archa-ai` builds the provider request, `archa-api` executes it and the tool calls (`archa-tools`),
saving the document after each tool call; steps arrive as events (name them in `events.rs` when the loop lands).

## 4. MCP tool call (external agent)

External agent → `archa mcp serve` (`apps/cli/src/commands/mcp.rs`) → `archa-mcp` `McpServer::serve` → `handle`
(`tools/call`) → `Api::call_tool(document, name, args)` → `archa-tools` `ToolRegistry::call` (e.g. `list_frames`) →
`archa-storage` saves the document. `tools/list` is `Api::list_tools`. The in-app agent uses the same `Api::call_tool`.

## 5. CLI export

`archa export doc.json --format pdf --out out.pdf` → `apps/cli/src/commands/export.rs` → `Api::parse_document` →
`Api::export` → `archa_export::export`. Errors map to exit code 1 (failed) or 2 (`not_implemented`).

## 6. Smaller flows

- **Updater**: `features/settings` → `platform.updater.check` → `check_for_updates` → `apps/desktop/src/updater.rs` (shell only, no
  `archa-api`: it needs the Tauri app handle and later `tauri-plugin-updater`).
- **In-app browser status**: `features/browser` → `platform.browser.getState` → `browser_status` →
  `archa-tauri-browser::BrowserProfile`. The shell may use `crates/tauri/*` directly (it is the shell's own platform layer);
  results still use DTOs from `archa-api::dto`.
