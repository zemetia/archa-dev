# CDP spike results

This spike tested six technical risks of driving an embedded WebView2 browser panel in Tauri 2 on Windows through WebView2's native `CallDevToolsProtocolMethod` COM API. All six scenarios passed, two with localized workarounds (airspace overlays and off-screen parking for hidden screenshots). Results come from scripted runs against the live desktop shell ([07-cdp-spike.md](07-cdp-spike.md)) and feed [ADR-0006](../adr/0006-browser-control-route.md). The WebView2 runtime tested was `159.0.4402.72`.

Overall verdict: **GO for the native WebView2 route on Windows.**

## Verdicts

| #   | Risk                             | Verdict              | One-line reason                                                                                             |
| --- | -------------------------------- | -------------------- | ----------------------------------------------------------------------------------------------------------- |
| 1   | CDP plumbing and threading       | PASS                 | All core CDP calls, events, and 160 concurrent calls succeeded without blocking the UI thread.              |
| 2   | Second webview, bounds, airspace | PASS with workaround | Bounds track the React slot; HTML overlays hide behind the native view, solved by swapping to a snapshot.   |
| 3   | Separate profile and persistence | PASS                 | Separate `EBWebView` data dir isolates cookies from the UI and persists `Max-Age` cookies across restarts.  |
| 4   | DPI scaling                      | PASS                 | Coordinates map cleanly across 100%, 125%, 150%, and 200% (`screenshot px / ratio = CSS px`).               |
| 5   | Screenshots while hidden         | PASS with workaround | `webview.hide()` stops screenshot replies; parking off-screen at `(-20000, -20000)` keeps rendering intact. |
| 6   | Cross-origin iframes (OOPIF)     | PASS                 | `Target.setAutoAttach(flatten)` attaches a session for DOM reads and both page and session clicks hit.      |

## 1. CDP plumbing and threading

**What was tested:** [s1_plumbing.rs](../../crates/tauri/archa-tauri-browser/src/spike/s1_plumbing.rs) against [fixtures.rs](../../crates/tauri/archa-tauri-browser/src/spike/fixtures.rs), exercised through [native.rs](../../crates/tauri/archa-tauri-browser/src/native.rs), [webview.rs](../../crates/tauri/archa-tauri-browser/src/webview.rs), and [control.rs](../../crates/tauri/archa-tauri-browser/src/control.rs).

**Result:**

- `Page.loadEventFired` arrived after `Page.navigate` in `15 ms`; `Runtime.evaluate(1 + 1) == 2`; `DOM.getOuterHTML` returned `794 bytes`.
- `Page.captureScreenshot` produced a `1479x560` px viewport PNG and a `1460x3773` px full-page PNG clipped via `Page.getLayoutMetrics` (capped at `MAX_FULL_PAGE_HEIGHT = 8000` CSS px; width differs by the scrollbar).
- `Input.dispatchMouseEvent` landed on `#target` with `isTrusted: true` (`x: 260.0, y: 180.0, dpr: 1.25`). `Input.insertText` typed `"hello"` into `#name`, and `Input.dispatchKeyEvent` appended `'a'` (`"helloa"`, keys `["Enter","a"]`). `Runtime.consoleAPICalled` arrived in order.
- `160` concurrent `Runtime.evaluate` calls from 4 threads all answered in `42 ms` with `0 ms` worst UI-thread round trip.
- Calling from the UI thread timed out (`2.0027372s` in the 2 s spike check) instead of deadlocking forever. Protocol errors returned opaque HRESULT text only: `Err(Cdp("Class not registered"))` and `Err(Cdp("The parameter is incorrect."))`.

**Chosen approach:** Every COM object stays on the UI thread inside `Webview::with_webview` closures and returns via an `mpsc` channel (`CALL_TIMEOUT = 20 s`). All Tauri commands touching the browser use `#[tauri::command(async)]` in [browser.rs](../../apps/desktop/src/commands/browser.rs) so callers never run on the UI thread.

**Evidence:** [report-all.md](assets/cdp-spike/report-all.md), [s1-viewport.png](assets/cdp-spike/s1-viewport.png), [s1-fullpage.png](assets/cdp-spike/s1-fullpage.png).

**Impact on stage 7 and MCP tools:** The `CdpBrowser` and `WebviewCdp` transport already back `BrowserControl` (`browser_navigate`, `browser_click`, `browser_type`, `browser_screenshot`, `browser_read_source`). Stage 7 only needs to finish remaining Electron action parity and surface clear context around opaque HRESULT errors.

## 2. Second webview, bounds, airspace

**What was tested:** [s2_panel.rs](../../crates/tauri/archa-tauri-browser/src/spike/s2_panel.rs) driving [panel.rs](../../crates/tauri/archa-tauri-browser/src/panel.rs) and [BrowserPanel.tsx](../../apps/desktop/ui/src/features/browser/components/BrowserPanel.tsx).

**Result:**

- `ResizeObserver` -> `browser_set_bounds` created the child webview via `Window::add_child` (Tauri `unstable` feature) and tracked layout across resizes at scale `1.25`: initial `271,141 1478x560 px` (slot `216.8,112.8 1182.4x448.0 css px`), grown `271,141 1553x560 px` (`1242.4x448.0 css px`), shrunk `271,141 1053x560 px` (`842.4x448.0 css px`).
- Leaving the Browser route hid the native view (`Rgb(244, 244, 248)`) and returning restored it (`Rgb(0, 176, 80)`).
- Airspace confirmed: a `z-index` max red HTML overlay painted over plain UI (`Rgb(255, 0, 0)`) stayed hidden behind the native view (`Rgb(0, 176, 80)`).
- With the snapshot workaround active, the overlay rendered on top (`Rgb(255, 0, 0)`) over a matching still (`Rgb(0, 176, 80)`), and the live view restored cleanly on close.

**Chosen approach:** When a menu or modal opens over the browser slot, `BrowserPanel` requests a still via `browser_snapshot`, hides the native view with `browser_set_bounds(null)` (`BrowserPanel::hide`), and renders the React overlay over the `<img>` still. Alternatives if static stills ever become awkward: keep overlays outside the slot bounds, or render menus as native OS menus.

**Evidence:** [report-all.md](assets/cdp-spike/report-all.md), [s2-panel-visible.png](assets/cdp-spike/s2-panel-visible.png), [s2-snapshot.png](assets/cdp-spike/s2-snapshot.png).

![Airspace overlay hidden behind native view](assets/cdp-spike/s2-airspace-overlay.png)

![Airspace workaround showing menu over snapshot](assets/cdp-spike/s2-airspace-workaround.png)

**Impact on stage 7 and MCP tools:** Any React dropdown, modal, or toast overlapping the browser slot must trigger the snapshot-and-park hook. `browser_screenshot` is unaffected because it reads the live view directly.

## 3. Separate profile and persistence

**What was tested:** [s3_profile.rs](../../crates/tauri/archa-tauri-browser/src/spike/s3_profile.rs) across `all`, `persist-set`, and `persist-check` runs.

**Result:**

- Profile directory `<data dir>/browser/archa-browser` created its own WebView2 user-data folder (`entries: ["EBWebView"]`).
- Browser webview kept `session=s1; login=ok`; the UI webview on `localhost` saw none (`localhost | `).
- Across app restart, the persistent cookie (`login=ok`, `Max-Age=86400`) survived, while the session cookie (`session=s1`) did not survive (matching Chrome behavior).

**Chosen approach:** Pass `WebviewBuilder::data_directory` pointing to `BrowserProfile::in_app_data(&data_dir, "archa-browser")`. Electron's `persist:archa-browser` partition cannot be migrated to WebView2, so users will log in once again after cutover.

**Evidence:** [report-all.md](assets/cdp-spike/report-all.md), [report-persist-set.md](assets/cdp-spike/report-persist-set.md), [report-persist-check.md](assets/cdp-spike/report-persist-check.md).

**Impact on stage 7 and MCP tools:** Profile isolation works with zero extra wiring; phase 5 cutover UI and release notes should mention the one-time re-login.

## 4. DPI scaling

**What was tested:** [s4_dpi.rs](../../crates/tauri/archa-tauri-browser/src/spike/s4_dpi.rs) forcing `RasterizationScale` to `1.0`, `1.25`, `1.5`, and `2.0` on a machine whose real scale factor is `1.25`.

**Result:**

- Viewports and screenshot widths matched exact ratios: `1.0` -> `1053x560` CSS px / `1053` px PNG (`1.000`); `1.25` -> `843x448` / `1054` px (`1.250`); `1.5` -> `702x374` / `1053` px (`1.500`); `2.0` -> `527x280` / `1054` px (`2.000`).
- Odd logical panel bounds `301,151 641x421` mapped to `376,189 801x526` physical px at `1.25`.
- Selector clicks and vision-style clicks (`screenshot px / ratio`) hit `#s1` through `#s4` as `trusted` events at all four scales.

**Chosen approach:** Enforce one coordinate contract: panel bounds are logical px, CDP mouse coordinates are CSS px, and screenshots are device px (`ratio = png width / innerWidth`). Real multi-monitor drag scale changes were not tested, so `ShouldDetectMonitorScaleChanges` stays enabled in production.

**Evidence:** [report-all.md](assets/cdp-spike/report-all.md), [s4-dpi-100.png](assets/cdp-spike/s4-dpi-100.png), [s4-dpi-125.png](assets/cdp-spike/s4-dpi-125.png), [s4-dpi-200.png](assets/cdp-spike/s4-dpi-200.png).

![DPI 150% test page](assets/cdp-spike/s4-dpi-150.png)

**Impact on stage 7 and MCP tools:** `browser_screenshot` and coordinate-based click helpers must document or normalize device-to-CSS scaling (`px / dpr`) so vision agents do not misclick on HiDPI displays.

## 5. Screenshots while hidden

**What was tested:** [s5_hidden.rs](../../crates/tauri/archa-tauri-browser/src/spike/s5_hidden.rs) with a 6 s CDP timeout against `/tall`.

**Result:**

- Visible baseline screenshot: `802x527` px, `8625 bytes`.
- `webview.hide()` (`IsVisible = false`) timed out at `6012 ms`; `fromSurface: false` failed at `6007 ms`; `Emulation.setFocusEmulationEnabled` + `Page.bringToFront` timed out at `6005 ms`.
- Visible off-screen at `(-20000, -20000)` (`55 ms`), minimised main window (`49 ms`), and `BrowserPanel::hide()` (`40 ms`) all returned `802x527` px PNGs byte-identical to the baseline. Leaving the Browser route also succeeded (`44 ms`, `500x375` px).

**Chosen approach:** `BrowserPanel::hide()` never calls `webview.hide()`; it moves the webview to `(-20000, -20000)` so WebView2 keeps `IsVisible = true` and continues rendering frames.

**Evidence:** [report-all.md](assets/cdp-spike/report-all.md), [s5-baseline.png](assets/cdp-spike/s5-baseline.png), [s5-minimised.png](assets/cdp-spike/s5-minimised.png), [s5-panel-hide.png](assets/cdp-spike/s5-panel-hide.png), [s5-route-away.png](assets/cdp-spike/s5-route-away.png).

![Off-screen parked screenshot](assets/cdp-spike/s5-offscreen.png)

**Impact on stage 7 and MCP tools:** `browser_screenshot` works even when the user is on Canvas, Slides, or minimised, without revealing the pane or interrupting user focus.

## 6. Cross-origin iframes (OOPIF)

**What was tested:** [s6_oopif.rs](../../crates/tauri/archa-tauri-browser/src/spike/s6_oopif.rs) loading a `localhost` page embedding a `127.0.0.1` iframe.

**Result:**

- `Target.setAutoAttach(flatten)` emitted `Target.attachedToTarget` for the iframe (`url ""`, session `20A6480599066770A0B5AD26E2CB2AC6`).
- `CallDevToolsProtocolMethodForSession` read `"secret-in-iframe"` via `Runtime.evaluate` and fetched `DOM.getOuterHTML`, while the parent page returned `"blocked"`.
- A top-level click at `(170, 240)` landed on `#inner` (`ClickLog { page: "frame", x: 70.0, y: 40.0, trusted: true, id: "inner", dpr: 1.25 }`), and a frame-local click `(70, 40)` through the iframe session produced the exact same hit.

**Chosen approach:** Keep `Target.setAutoAttach(flatten)` enabled when iframe inspection is needed and dispatch DOM/JS calls through `send_to_session`.

**Evidence:** [report-all.md](assets/cdp-spike/report-all.md).

**Impact on stage 7 and MCP tools:** Snapshot ref extraction and `browser_click` / `browser_read_source` can traverse cross-origin frames by tracking attached target sessions, using `Target.getTargets` when URLs are needed.

## Routes compared

| Route                                       | Status                      | Security and UX trade-offs                                                                                            |
| ------------------------------------------- | --------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| Native `CallDevToolsProtocolMethod`         | **Chosen**                  | No open port, shared embedded panel, persistent `EBWebView` profile; Windows-only (`unsafe` isolated to `native.rs`). |
| `--remote-debugging-port` + `chromiumoxide` | Not measured, fallback only | Exposes localhost debugging port to any local process (reads cookies, runs JS, cannot be authenticated).              |
| Separate Edge window                        | Not measured, fallback only | Loses the embedded React panel and the shared in-app profile.                                                         |

## Decisions and costs

- **`unsafe` exception:** Isolated strictly to `crates/tauri/archa-tauri-browser/src/native.rs` (`#![allow(unsafe_code)]`; see [ADR-0006](../adr/0006-browser-control-route.md)).
- **Windows-only:** macOS and Linux return `Unsupported` on native CDP calls until a future sidecar/transport is added.
- **Tauri `unstable` feature:** Multiwebview (`Window::add_child`) relies on Tauri's `unstable` feature flag, whose API may shift across Tauri minor releases.
- **Park instead of hide:** `BrowserPanel::hide()` parks the webview at `(-20000, -20000)` to keep screenshots responsive.
- **Opaque protocol errors:** WebView2 strips CDP error descriptions down to HRESULT strings.
- **Page-scoped input:** `Input.*` events target the page directly without moving the user's real OS cursor.
- **MCP reach:** the browser is a webview inside the desktop process, so `browser_*` tools exist only where the desktop's `TauriBrowser` is injected (the in-app agent). The standalone `archa-mcp` and the CLI keep `NoBrowser` and never list them; exposing the browser to an external MCP client needs the desktop to host that MCP endpoint (or a local IPC to it), to be decided in stage 7.
- **Unlocked desktop for capture:** The pixel-sampling screen-capture check in `s2_panel.rs` requires an unlocked interactive session.

## Open points

1. Real multi-monitor OS scale changes (dragging across displays with different DPI) were simulated via `RasterizationScale`, not tested physically.
2. Session cookies without `Max-Age` or `Expires` clear on restart, matching Chrome.
3. `Target.attachedToTarget` delivers an empty `url` at attach time for OOPIFs; callers must query `Target.getTargets` afterward.
4. Downloads, file chooser dialogs, `window.open` popups, and permission prompts were out of scope for the spike and belong to stage 7.
5. CI cannot execute the scenarios because they need an unlocked desktop session; run them via `scripts/cdp-spike.ps1`.

## How to try it (owner)

Automated run from the repository root (takes about 4 minutes on the first compile; opens and drives a window, so do not touch the mouse or lock the screen):

```powershell
pnpm install
.\scripts\cdp-spike.ps1
```

Reports and screenshots are written to `target\cdp-spike\report-*.md`.

Manual check:

1. Run `cd apps\desktop; cargo tauri dev`.
2. Click **Browser** in the left navigation, enter a URL, and press **Go** to load it inside the dashed panel.
3. Resize the window and confirm the native webview follows the slot.
4. Click **Menu** to verify the dropdown renders over a viewport still (the airspace workaround).
