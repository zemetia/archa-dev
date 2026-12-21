# Spike: CDP browser control on WebView2

> **Done (stage 1):** results, verdicts and evidence are in [cdp-spike.md](cdp-spike.md); the decision is [ADR-0006](../adr/0006-browser-control-route.md). This page stays as the original plan.

**Goal:** prove (or disprove) early that the AI agent can drive an in-app browser inside Tauri, before any other
module depends on the answer. Time-box: 3 days. Output: a decision recorded as an ADR.

## Question

Can ArchaDev, on Windows with WebView2, do what the Electron `browser` tool does today: open pages, snapshot the DOM,
screenshot (viewport, full page, element), click/type/scroll with trusted input events, evaluate JS, read the console,
and keep a persistent login profile?

## Routes to try (in order of preference)

1. **WebView2 native `CallDevToolsProtocolMethod`.** Get `ICoreWebView2` through `Webview::with_webview` (Tauri's
   `with_webview` callback exposes the platform controller on Windows), call `CallDevToolsProtocolMethod(method, json)`
   and subscribe with `GetDevToolsProtocolEventReceiver`. No open network port; closest to Electron's `debugger`.
2. **Remote debugging port.** Launch WebView2 with `--remote-debugging-port=<random>` via
   `WebviewBuilder::additional_browser_args` (or `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`) and talk CDP over WebSocket.
   Works but exposes a local port to every local process: bind to localhost, random port, per-run token not possible
   with CDP, so treat as fallback only.
3. **Headless Chromium sidecar** (`chromiumoxide` / `chrome-remote-interface` style) with a separate user-data dir. Gives
   macOS/Linux a path, but the user sees a different engine than the pane.

## Experiments

| #   | Experiment                                                                                                     | Pass criteria                                               |
| --- | -------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| E1  | Create a secondary webview with fixed bounds over the main window; resize/move main window; change monitor DPI | Bounds follow within one frame, no focus loss in the UI     |
| E2  | `Page.navigate`, `Page.captureScreenshot` (viewport, `captureBeyondViewport`, clip to element)                 | PNG matches the visible page; full page <= 8000 px          |
| E3  | `Input.dispatchMouseEvent` click, `Input.insertText`, `Input.dispatchKeyEvent`                                 | A test page records `isTrusted === true` events             |
| E4  | `Runtime.evaluate` with `awaitPromise`, `Accessibility.getFullAXTree`                                          | Snapshot with stable refs for a sample of 5 sites           |
| E5  | Console and exceptions via `Runtime.consoleAPICalled` / `Log.entryAdded` events                                | Events arrive in order                                      |
| E6  | Profile persistence: log in to a test site, restart app                                                        | Session survives; profile dir is `BrowserProfile::data_dir` |
| E7  | `DOM.setFileInputFiles`, `Emulation.setDeviceMetricsOverride`                                                  | Upload and mobile emulation work                            |
| E8  | Hidden/occluded view: screenshot while the pane is closed                                                      | Either works or we reveal first (as Electron does)          |

## Where the code goes

`crates/tauri/archa-tauri-browser`:

- `cdp/{input,screenshot,dom}.rs` build protocol messages (already testable without a window).
- `webview.rs` implements `CdpTransport` over the webview (today returns `Unsupported`) and `TauriBrowser`, the
  `archa_tools::BrowserControl` the shell injects (ADR-0005). `control.rs` (`CdpBrowser`) maps the agent actions
  (navigate, click, type, screenshot, read source) onto CDP commands, so finishing the spike only means making
  `WebviewCdp::send` real.
- `profile.rs` owns the persistent profile location.

## Decision output

Write `docs/adr/0006-browser-control-route.md` with: chosen route, what failed and why, macOS/Linux stance, and the list
of Electron browser actions that are supported on day one of the beta. If routes 1 and 2 both fail, the fallback is
shipping the beta without agent browser control and keeping Electron for that feature until a sidecar exists.

## Out of scope

Full action parity, the snapshot ref algorithm port, set-of-marks labels, download manager. Those are the real port (phase 4).
