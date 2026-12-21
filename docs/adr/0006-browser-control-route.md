# ADR-0006: Browser control route (native WebView2 CDP) and one `unsafe` module

- Status: accepted (owner approved the `unsafe` exception on 2026-12-21)
- Date: 2026-12-21
- Deciders: owner (Zemetia)

Result of the stage-1 spike; evidence in [cdp-spike.md](../blueprint/cdp-spike.md).

## Context

The AI agent must drive the in-app browser (click, type, read the page, screenshot) like the Electron app does. The spike
tried the first route of [07-cdp-spike.md](../blueprint/07-cdp-spike.md): WebView2's native CDP API from Rust. All six
risks passed, two of them with a workaround (airspace, hidden views).

## Decision

1. **Route.** `archa-tauri-browser` talks CDP through `ICoreWebView2::CallDevToolsProtocolMethod`, event receivers and
   `CallDevToolsProtocolMethodForSession` (for cross-process iframes). No port is opened and no extra process runs.
   The remote-debugging-port route (plus `chromiumoxide`) stays a documented fallback only: it lets any local process
   control the browser and read its cookies.
2. **The browser is a second webview in the main window** (Tauri `unstable` multiwebview, label `browser`) with its own
   user-data folder `<data dir>/browser/archa-browser`, positioned by Rust from the bounds that the React panel reports.
3. **Workarounds that are part of the design:** a native view always paints above HTML (airspace), so UI that must
   overlap it swaps the view for a snapshot first; a view hidden with `Webview::hide` stops answering screenshots, so
   `BrowserPanel::hide` parks it off-screen instead.
4. **One `unsafe` module.** Every COM method in `webview2-com` is `unsafe fn`, so rule 9 ("no `unsafe`") gets one
   exception: `archa-tauri-browser` sets `unsafe_code = "deny"` instead of the workspace's `forbid` (its `[lints]` table is
   otherwise identical), and only `src/native.rs` has `#![allow(unsafe_code)]`. It is Windows-only, about 150 lines, each
   block has a `// SAFETY:` comment, and it exposes only `serde_json::Value`, `String` and `f64`. Every COM object is
   created and used inside `Webview::with_webview` closures on the UI thread; results return over a channel. All other
   crates keep `forbid(unsafe_code)`.

## Consequences

- Rule 9 in CLAUDE.md, GEMINI.md and AGENTS.md reads: `unsafe` is allowed only in `crates/tauri/archa-tauri-browser/src/native.rs`, each block with a `// SAFETY:` comment; everywhere else it stays forbidden. Changes to that file need review.
- Enforced twice: by lint (workspace `forbid`; `deny` in that one crate with `allow` only in `native.rs`) and by `scripts/check-boundaries.mjs` (rule R11: no `unsafe` or `unsafe_code` outside `native.rs`, every block there has `SAFETY:`, every other crate inherits the workspace lints).
- Callers of the browser must not run on the UI thread: Tauri commands that use it are `#[tauri::command(async)]`.
- CDP works on Windows only; other platforms report `Unsupported` until a route is chosen for them.
- Rejected alternative: the remote-debugging-port route (no `unsafe`, but any local process could control the browser).
