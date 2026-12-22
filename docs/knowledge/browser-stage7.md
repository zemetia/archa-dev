# Stage 7 In-App Browser Notes & Deferred Debt

Status of the Tauri Stage 7 browser port (PR #52):

## Implemented
- Shared pure-Rust URL normalization and strict navigation allowlist (`crates/common/archa-tools/src/url.rs`):
  - Allows `http:` and `https:` only on navigation paths (`open`, `tabs:new`, `browser_navigate`, UI address bar, and `on_navigation`).
  - Rejects control characters, backslashes in authority, `javascript:` (case-insensitive), `vbscript:`, `chrome:`, `edge:`, `about:`, `file:`, `data:`, `tauri:`, `tauri.localhost` (including trailing-dot forms like `tauri.localhost.`), and link-local cloud metadata `169.254.0.0/16`.
  - Allows `localhost` and `127.0.0.0/8` for local dev preview parity with Electron v1.20.0.
  - Encodes `search_url` spaces as `%20`.
- Multi-tab `BrowserPanel` sharing a single persistent `BrowserProfile` (`data_directory`) with unique monotonic labels (`browser-t{seq}`), atomic `set_bounds`, and `WebviewCdp::drop` cleanup calling `remove_DevToolsProtocolEventReceived`.
- `browser` MCP tool with Electron v1.20.0 action names (`open`, `search`, `back`, `forward`, `reload`, `snapshot`, `screenshot`, `images`, `element`, `console`, `download`, `click`, `hover`, `type`, `press`, `scroll`, `select`, `drag`, `upload`, `wait`, `evaluate`, `resize`, `tabs`, `cdp`, `source` with `what`/`offset`).
- Ref-based `snapshot` (`window.__archa_refs` assigning `[ref=eN]`).

## Known Limitations / Deferred to Follow-Up PRs
1. **Host-dispatched actions (`upload`, `download`, `tabs`, dynamic `cdp`):**
   `CdpBrowser::run_action` currently returns a clear error explaining that these actions require browser panel host dispatch. They will be wired directly to `BrowserPanel` + filesystem/CDP in a dedicated follow-up PR.
2. **WebView2 default sensor permissions (camera / microphone / geolocation):**
   `tauri::webview::WebviewBuilder` does not currently expose `ICoreWebView2::add_PermissionRequested`, so WebView2's default permission prompt behavior applies until a dedicated COM handler is added in `native.rs` (the single `unsafe`-permitted file per ADR-0006).
3. **WebView2 `on_new_window` handler:**
   Opening `target="_blank"` links in a new tab requires wiring `NewWindowRequested` in `native.rs` or Tauri's `on_new_window` hook.
4. **Full Export Website (`packages/formats/src/export/html.ts`) and `import_capture`:**
   Queued as a separate PR to keep PR #52 focused. Item #22 ("HTML as a node") remains undecided and is NOT designed here.
