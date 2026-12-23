# Stage 7 In-App Browser Notes & Deferred Debt

Status of the Tauri Stage 7 browser port (PR #52 + PR B completeness/security + QA fixes):

## Implemented
- Shared pure-Rust URL normalization and strict navigation allowlist (`crates/common/archa-tools/src/url.rs` and `apps/desktop/ui/src/features/slides/state/slidesModel.ts`):
  - Allows `http:` and `https:` only on navigation/embed paths (`open`, `tabs:new`, `browser_navigate`, UI address bar, `on_navigation`, `download`, `source: raw`/`css`/`js`, and `NewWindowRequested`).
  - Rejects control characters, backslashes in authority, `javascript:` (case-insensitive), `vbscript:`, `chrome:`, `edge:`, `about:`, `file:`, `data:`, `tauri:`, `tauri.localhost` (including trailing-dot forms like `tauri.localhost.`), and link-local cloud metadata `169.254.0.0/16` across dotted-quad, integer, hex, octal, IPv4-mapped IPv6 (`[::ffff:a9fe:a9fe]`, `[::ffff:169.254.169.254]`), IPv4-compatible IPv6 (`[::a9fe:a9fe]`, `[::169.254.169.254]`), SIIT (`[::ffff:0:a9fe:a9fe]`), NAT64 (`[64:ff9b::a9fe:a9fe]`, `[64:ff9b::169.254.169.254]`, `[64:ff9b:1::a9fe:a9fe]`), 6to4 (`[2002:a9fe:a9fe::]`), and Teredo (`[2001:0:a9fe:a9fe::]`, `[2001:0::5601:5601]`).
  - Allows `localhost`, `127.0.0.0/8`, and legitimate public IPv6/NAT64 addresses for local dev preview parity with Electron v1.20.0.
  - Encodes `search_url` spaces as `%20`.
- Multi-tab `BrowserPanel` sharing a single persistent `BrowserProfile` (`data_directory`) with unique monotonic labels (`browser-t{seq}`), `MAX_TABS = 16` cap, atomic `set_bounds`, live `can_go_back`/`can_go_forward`, `on_active_change` syncing `TauriBrowser::set_active_label`, and `WebviewCdp::drop` cleanup calling `remove_DevToolsProtocolEventReceived`.
- **Deadlock-free threading model:**
  - `BrowserPanel` never holds `inner` Mutex across `attach_tab_handlers` (which round-trips to the UI thread).
  - `TauriBrowser::control()` never holds `attached` Mutex across `WebviewCdp::attach`.
  - Native COM callbacks only perform a non-blocking `try_send` into a single bounded channel (`EVENT_QUEUE_CAPACITY = 64`) processed by one background dispatcher thread (`archa-browser-events`), eliminating unbounded `thread::spawn` per popup.
- `browser` MCP tool with 25 actions total (24 Electron `BROWSER_ACTIONS` + `source` with `what`/`offset`/`url`; no non-Electron `navigate`/`read_source` aliases):
  - `upload`: validates 1..=20 existing absolute file paths, max 50 MiB/file and 100 MiB total, and calls `DOM.setFileInputFiles` via CDP `objectId`. **Risk note:** matches Electron behavior — an agent can attach any local file readable by the user account when explicitly invoked; keep approval prompts enabled for untrusted sites.
  - `download`: supports `capture: true` element screenshot, `data:` URLs, `http(s)` URLs (via `ureq` with **`max_redirects(0)` and manual per-hop `normalize_navigation_url` validation**, max 5 hops), and element image source extraction; sniffs MIME from magic bytes, enforces 30 MiB cap, rejects relative/`..`/symlinks escaping destination, sanitizes Windows reserved names (`CON`, `NUL`, `COM1`..`COM9`, etc.), ADS colons, and trailing dots/spaces, and **never overwrites** existing files (even with explicit file paths). **Intentional difference from Electron `browser-image.ts:61`:** `download` refuses `file:` and arbitrary local paths to prevent agent-driven local file exfiltration.
  - `tabs`: wired via `BrowserPanelHost` (`list`, `new`, `switch`, `close`, `panel`), updates `TauriBrowser::set_active_label`, and emits `browser:state`.
  - `cdp`: dynamic CDP dispatch guarded by an **explicit non-wildcard allowlist** (`is_allowed_cdp_method` in `cdp/mod.rs`). Excludes `Page.navigate`, `Page.setDownloadBehavior`, `Page.setBypassCSP`, `Page.addScriptToEvaluateOnNewDocument`, `Page.printToPDF`, `Runtime.evaluate`/`callFunctionOn`, `Network.getCookies`/`getAllCookies`/`setExtraHTTPHeaders`, `Target.*`, `Emulation.setUserAgentOverride`, `Browser.*`, `SystemInfo.*`, `Tracing.*`, and `Fetch.*`. Output truncated at 20,000 chars.
  - `source`: supports `dom` (`DOM.getOuterHTML`), `raw` (anonymous raw HTTP GET from server via `ureq`, not DOM, 5 MiB cap, per-hop redirect validation), `css` & `js` (accepts optional `url` param, returns `sheets`/`scripts` list + paginated content), and `network` (`Network.enable` runs early on `WebviewCdp::attach`; returns formatted `STATUS  SIZE    MIME  URL` table + `entries`), paginated by `offset` (50,000 chars/page).
- **WebView2 COM event & permission hooks (`crates/tauri/archa-tauri-browser/src/native.rs`, the single `unsafe`-permitted file per ADR-0006):**
  - `PermissionRequested`: denies **all** permissions including `COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ` (matches Electron's deny-by-default; WebView2 has no separate `clipboard-sanitized-write` or `fullscreen` enum variant), and sets `Handled(true)` on `ICoreWebView2PermissionRequestedEventArgs2`.
  - `NewWindowRequested`: sets `Handled(true)` to block native popups and queues allowlisted URLs to open a new tab on the background dispatcher thread.
  - `NavigationStarting` / `NavigationCompleted` / `HistoryChanged` / `DocumentTitleChanged`: update tab `loading`, `url`, `can_go_back`, `can_go_forward`, and `title` live and emit `browser:state`; `NavigationStarting` clears snapshot refs **only for that tab's webview label** (`clear_refs_for_label`).
  - Partial handler registration failures roll back all previously registered tokens via `remove_tokens`; every callback runs inside `std::panic::catch_unwind`; `TabHandlerGuard` detaches handlers before `webview.close()`.
- **Host-side ref-based `snapshot`:** `CdpBrowser` keeps `Mutex<HashMap<String, RefEntry>>` (`ref` → selector + expected `tag` + `label`) in Rust (never on `window`). `navigate`, `back`, `forward`, `reload`, and per-tab `NavigationStarting` clear the ref map; `resolve_selector` is **fail-closed** if verification `eval` fails, and verifies both `tag` and `label` before acting.

## Known Limitations / Intentionally Deferred
1. **Export Website (`packages/formats/src/export/html.ts`) & `import_capture`:**
   Handled in parallel PR A (not touched here).
2. **`SlidesPanel` UI:**
   Handled in parallel PR C (not touched here).
3. **WebView2 cookie-jar sharing for `download` / `source: raw`/`css`/`js`:**
   `download` and `source: raw`/`css`/`js` use `ureq` anonymously (with SSRF/redirect guards and size limits) rather than WebView2's internal cookie store; login-gated pages will be fetched anonymously or return 401/403 (for images, fallback is `download { ref, capture: true }`).
4. **Live WebView2 E2E test execution:**
   Unit tests run against mock `CdpTransport`, local `TcpListener` redirect tests, and pure-Rust policy functions on CI; exercising real WebView2 COM callbacks still requires running the desktop app on Windows.
