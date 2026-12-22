# Stage 7 In-App Browser Notes & Deferred Debt

Status of the Tauri Stage 7 browser port (PR #52):

## Implemented
- Shared pure-Rust URL normalization and strict navigation allowlist (`crates/common/archa-tools/src/url.rs`):
  - Allows `http:` and `https:` only on navigation paths (`open`, `tabs:new`, `browser_navigate`, UI address bar, and `on_navigation`).
  - Rejects control characters, backslashes in authority, `javascript:` (case-insensitive), `vbscript:`, `chrome:`, `edge:`, `about:`, `file:`, `data:`, `tauri:`, `tauri.localhost` (including trailing-dot forms like `tauri.localhost.`), and link-local cloud metadata `169.254.0.0/16` (including integer, hex, octal, and IPv4-mapped IPv6 forms like `[::ffff:a9fe:a9fe]` and `[::ffff:169.254.169.254]`).
  - Allows `localhost` and `127.0.0.0/8` for local dev preview parity with Electron v1.20.0.
  - Encodes `search_url` spaces as `%20`.
- Multi-tab `BrowserPanel` sharing a single persistent `BrowserProfile` (`data_directory`) with unique monotonic labels (`browser-t{seq}`), atomic `set_bounds`, live `can_go_back`/`can_go_forward` refreshed via `Page.getNavigationHistory` on navigation/history/switch actions, and `WebviewCdp::drop` cleanup calling `remove_DevToolsProtocolEventReceived`.
- `browser` MCP tool with 25 actions total (24 Electron `BROWSER_ACTIONS` + `source` with `what`/`offset`; no non-Electron `navigate`/`read_source` aliases).
- **Host-side ref-based `snapshot`:** `CdpBrowser` keeps a `Mutex<HashMap<String, String>>` (`ref` → deterministic CSS path) in Rust (never on `window`), preventing untrusted page scripts from overwriting or freezing refs. `click`, `hover`, `type`, `select`, `drag` (`ref` & `toRef`), and `element` resolve refs from this map; `navigate` clears it.

## Known Limitations / Deferred to Follow-Up PRs
1. **Host-dispatched actions (`upload`, `download`, `tabs` panel op, dynamic `cdp`, and `source` modes `css`/`js`/`network`):**
   - `tabs` is registered on the `browser` tool and validates `op: "new"` URLs, while panel-level execution of `upload`, `download`, `tabs`, dynamic `cdp`, and `source` `css`/`js`/`network` is deferred to a follow-up PR.
   - `CdpBrowser::run_action` / `BrowserTool` return clear errors for these unimplemented host paths rather than silently ignoring arguments.
2. **WebView2 default sensor permissions (camera / microphone / geolocation):**
   `tauri::webview::WebviewBuilder` does not currently expose `ICoreWebView2::add_PermissionRequested`, so WebView2's default permission prompt behavior applies until a dedicated COM handler is added in `native.rs` (the single `unsafe`-permitted file per ADR-0006).
3. **WebView2 `on_new_window` & navigation event hooks:**
   Opening `target="_blank"` links in a new tab and pushing live `title`/`loading`/link-click history updates require wiring `NewWindowRequested`, `NavigationStarting`/`Completed`, `HistoryChanged`, and `DocumentTitleChanged` in `native.rs`.
4. **Export Website (`packages/formats/src/export/html.ts`) & `import_capture`:**
   Queued as a separate PR to keep PR #52 focused.
