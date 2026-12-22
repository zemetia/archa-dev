# Stage 7 In-App Browser Notes & Deferred Debt

Status of the Tauri Stage 7 browser port (PR #52 + PR B completeness/security):

## Implemented
- Shared pure-Rust URL normalization and strict navigation allowlist (`crates/common/archa-tools/src/url.rs` and `apps/desktop/ui/src/features/slides/state/slidesModel.ts`):
  - Allows `http:` and `https:` only on navigation/embed paths (`open`, `tabs:new`, `browser_navigate`, UI address bar, `on_navigation`, `download`, `source: raw`, and `NewWindowRequested`).
  - Rejects control characters, backslashes in authority, `javascript:` (case-insensitive), `vbscript:`, `chrome:`, `edge:`, `about:`, `file:`, `data:`, `tauri:`, `tauri.localhost` (including trailing-dot forms like `tauri.localhost.`), and link-local cloud metadata `169.254.0.0/16` across dotted-quad, integer, hex, octal, IPv4-mapped IPv6 (`[::ffff:a9fe:a9fe]`, `[::ffff:169.254.169.254]`), IPv4-compatible IPv6 (`[::a9fe:a9fe]`, `[::169.254.169.254]`), and NAT64 prefixes (`[64:ff9b::a9fe:a9fe]`, `[64:ff9b::169.254.169.254]`, `[64:ff9b:1::a9fe:a9fe]`).
  - Allows `localhost`, `127.0.0.0/8`, and legitimate public IPv6/NAT64 addresses for local dev preview parity with Electron v1.20.0.
  - Encodes `search_url` spaces as `%20`.
- Multi-tab `BrowserPanel` sharing a single persistent `BrowserProfile` (`data_directory`) with unique monotonic labels (`browser-t{seq}`), atomic `set_bounds`, live `can_go_back`/`can_go_forward`, and `WebviewCdp::drop` cleanup calling `remove_DevToolsProtocolEventReceived`.
- `browser` MCP tool with 25 actions total (24 Electron `BROWSER_ACTIONS` + `source` with `what`/`offset`; no non-Electron `navigate`/`read_source` aliases):
  - `upload`: validates non-empty existing absolute file paths and calls `DOM.setFileInputFiles` via CDP `objectId`.
  - `download`: supports `capture: true` element screenshot, `data:` URLs, `http(s)` URLs (via `ureq` with redirect re-validation and SSRF checks), and element image source extraction; sniffs MIME from magic bytes, enforces 30 MiB cap, rejects relative/`..` paths, and avoids overwriting inside target folders.
  - `tabs`: wired via `BrowserPanelHost` (`list`, `new`, `switch`, `close`, `panel`) and emits `browser:state`.
  - `cdp`: dynamic CDP dispatch guarded by `is_allowed_cdp_method` allowlist (blocking `Browser.*`, `SystemInfo.*`, `Tracing.*`, `Fetch.*`, etc.), truncating JSON output at 20,000 chars.
  - `source`: supports `dom` (`DOM.getOuterHTML`), `raw` (raw HTTP GET from server via `ureq`, not DOM, 5 MiB cap), `css`, `js`, and `network` (from `Network.requestWillBeSent`/`Network.responseReceived` events), paginated by `offset` (50,000 chars/page).
- **WebView2 COM event & permission hooks (`crates/tauri/archa-tauri-browser/src/native.rs`, the single `unsafe`-permitted file per ADR-0006):**
  - `PermissionRequested`: denies all permissions except clipboard (`COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ`) and sets `Handled(true)` so default prompts never appear. Note: WebView2 has no separate `fullscreen` or `clipboard-sanitized-write` enum variant.
  - `NewWindowRequested`: sets `Handled(true)` to block native popups and opens allowlisted URLs in a new tab off the UI callback thread (matching Electron `setWindowOpenHandler`).
  - `NavigationStarting` / `NavigationCompleted` / `HistoryChanged` / `DocumentTitleChanged`: update tab `loading`, `url`, `can_go_back`, `can_go_forward`, and `title` live and emit `browser:state`; `NavigationStarting` clears snapshot refs.
  - Every COM callback runs inside `std::panic::catch_unwind`; all tokens are stored in `TabHandlerGuard` and removed cleanly via `remove_*` on tab close / drop.
- **Host-side ref-based `snapshot`:** `CdpBrowser` keeps `Mutex<HashMap<String, RefEntry>>` (`ref` → selector + expected `tag` + `label`) in Rust (never on `window`). `navigate`, `back`, `forward`, `reload`, and native `NavigationStarting` clear the ref map; ref resolution verifies the target element's tag before acting.

## Known Limitations / Intentionally Deferred
1. **Export Website (`packages/formats/src/export/html.ts`) & `import_capture`:**
   Handled in parallel PR A (not touched here).
2. **`SlidesPanel` UI:**
   Handled in parallel PR C (not touched here).
3. **WebView2 cookie-jar sharing for `download` / `source: raw`:**
   `download` and `source: raw` use `ureq` with SSRF/redirect guards and size limits rather than WebView2's internal cookie store; authenticated/session-gated image downloads can use `download { ref, capture: true }` as fallback.
4. **Live WebView2 E2E test execution:**
   Unit tests run against mock `CdpTransport` and pure-Rust helpers on CI; exercising real WebView2 COM callbacks (`PermissionRequested`, `NewWindowRequested`, `HistoryChanged`, `DocumentTitleChanged`) still requires running the desktop app on Windows.
