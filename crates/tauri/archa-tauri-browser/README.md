# archa-tauri-browser

In-app browser for Tauri: a webview with a persistent profile plus a CDP client (input, screenshot, DOM).

## Depends on

`tauri`, and `archa-tools` for the `BrowserControl` trait it implements (`CdpBrowser` over any CDP transport; `TauriBrowser`,
which the desktop shell injects into `archa-api`). Nothing else from the workspace, so the spike stays small.

May depend on `tauri` (one of the two places allowed to).

## Usage

```rust
use archa_tauri_browser::cdp::{input, screenshot};

let click = input::mouse_click(100.0, 200.0);
assert_eq!(click.len(), 2);
assert_eq!(screenshot::capture(false).method, "Page.captureScreenshot");
```

## What is real (stage 1 spike, see docs/blueprint/cdp-spike.md)

- `native.rs`: WebView2 `CallDevToolsProtocolMethod`, event receivers and per-session calls. The only `unsafe` module
  (ADR-0006). Never call it from the UI thread.
- `panel.rs`: the second webview in the main window with its own profile; `hide()` parks it off-screen.
- `control.rs`: `CdpBrowser`, the `BrowserControl` actions plus `click_at`, `press_key`, `eval`.
- `spike/`: the scripted scenarios (`ARCHA_CDP_SPIKE=all`, `scripts/cdp-spike.ps1`); developer tool, not product code.

## Layout

`src/lib.rs` holds public exports only. `src/error.rs` holds this crate's one error type. Logic lives in the
sub-modules; integration tests live in `tests/`.
