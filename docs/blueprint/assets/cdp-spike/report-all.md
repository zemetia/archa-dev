# CDP spike report (all)

## 1. CDP plumbing: Pass

- note webview label = browser
- ok Page.loadEventFired received after Page.navigate (15 ms)
- ok Runtime.evaluate(1 + 1) == 2
- note page says: "click|Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36 Edg/159.0.0.0"
- ok DOM.getOuterHTML returned the page (794 bytes)
- ok viewport screenshot is a PNG, Some((1479, 560)) px
- ok full-page screenshot is taller than the viewport: 1460x3773 vs 1479x560 (width differs by the scrollbar)
- ok Input.dispatchMouseEvent click reached #target as isTrusted: Some(ClickLog { page: "click", x: 260.0, y: 180.0, trusted: true, id: "target", dpr: 1.25 })
- ok Input.insertText typed into #name, page shows "hello"
- ok Input.dispatchKeyEvent 'a' appended a real keystroke, page shows "helloa"
- ok Input.dispatchKeyEvent keys seen by the page: ["Enter","a"]
- ok Runtime.consoleAPICalled event delivered
- ok unknown CDP method is an error, not a hang: Err(Cdp("Class not registered"))
- note protocol error text (missing parameter) as WebView2 reports it: Err(Cdp("The parameter is incorrect."))
- ok 160 concurrent Runtime.evaluate calls from 4 threads all answered (160) in 42 ms
- ok UI thread stayed responsive during the calls: worst main-thread round trip 0 ms
- note calling from the UI thread itself: Some((true, 2.0027372s)) (error after the timeout, no permanent freeze; callers must not do it)

## 2. second webview, bounds, airspace: PassWithWorkaround

- ok React's ResizeObserver -> browser_set_bounds created the second webview in the main window
- ok initial layout: webview 271,141 1478x560 px follows the React slot 216.8,112.8 1182.4x448.0 css px at scale 1.25
- ok after growing the window: webview 271,141 1553x560 px follows the React slot 216.8,112.8 1242.4x448.0 css px at scale 1.25
- ok after shrinking the window: webview 271,141 1053x560 px follows the React slot 216.8,112.8 842.4x448.0 css px at scale 1.25
- ok screen shows the browser page in the slot: Rgb(0, 176, 80)
- ok leaving the Browser route hides the native view: Rgb(244, 244, 248)
- ok returning shows it again: Rgb(0, 176, 80)
- ok control: the HTML overlay is drawn over plain UI: Rgb(255, 0, 0)
- ok AIRSPACE CONFIRMED: an HTML overlay with z-index max over the native view stays hidden behind it (pixel Rgb(0, 176, 80), overlay is red)
- ok workaround: with the view swapped for a still, the overlay shows on top: Rgb(255, 0, 0)
- ok workaround: the still looks like the live page: Rgb(0, 176, 80)
- work airspace: native view always paints above HTML; while a menu/dialog is open the UI swaps the view for a snapshot (browser_snapshot) and hides it (browser_set_bounds(null)); implemented in BrowserPanel (Menu button)
- ok view restored after the overlay closed

## 3. separate profile (same process): Pass

- ok profile dir <out>\data\browser\archa-browser holds a WebView2 user-data folder (EBWebView); entries: ["EBWebView"]
- ok browser webview keeps the cookies the server set: `session=s1; login=ok`
- ok the UI webview (same host name) does NOT see them, so the profiles are separate: `localhost | `
- note httpbin.org/cookies/set?spike=1 -> "{\n \"cookies\": {\n \"spike\": \"1\"\n }\n}\n"

## 4. DPI: Pass

- note this machine's real window scale factor: 1.25
- ok scale 1: WebView2 applied 1, page sees devicePixelRatio 1, viewport 1053x560 css px
- ok scale 1: screenshot is 1053 px wide = viewport x 1.000 (device pixels, not css px)
- ok scale 1: click by selector on #s1 -> Ok("hit s1 at 30.0,30.0, trusted, dpr 1")
- ok scale 1: click from screenshot pixels (30,30) / 1.00 on #s1 -> Ok("hit s1 at 30.0,30.0, trusted, dpr 1")
- ok scale 1: click by selector on #s2 -> Ok("hit s2 at 320.0,30.0, trusted, dpr 1")
- ok scale 1: click from screenshot pixels (320,30) / 1.00 on #s2 -> Ok("hit s2 at 320.0,30.0, trusted, dpr 1")
- ok scale 1: click by selector on #s3 -> Ok("hit s3 at 30.0,220.0, trusted, dpr 1")
- ok scale 1: click from screenshot pixels (30,220) / 1.00 on #s3 -> Ok("hit s3 at 30.0,220.0, trusted, dpr 1")
- ok scale 1: click by selector on #s4 -> Ok("hit s4 at 320.0,220.0, trusted, dpr 1")
- ok scale 1: click from screenshot pixels (320,220) / 1.00 on #s4 -> Ok("hit s4 at 320.0,220.0, trusted, dpr 1")
- ok scale 1.25: WebView2 applied 1.25, page sees devicePixelRatio 1.25, viewport 843x448 css px
- ok scale 1.25: screenshot is 1054 px wide = viewport x 1.250 (device pixels, not css px)
- ok scale 1.25: click by selector on #s1 -> Ok("hit s1 at 30.0,30.0, trusted, dpr 1.25")
- ok scale 1.25: click from screenshot pixels (38,38) / 1.25 on #s1 -> Ok("hit s1 at 30.0,30.0, trusted, dpr 1.25")
- ok scale 1.25: click by selector on #s2 -> Ok("hit s2 at 320.0,30.0, trusted, dpr 1.25")
- ok scale 1.25: click from screenshot pixels (400,38) / 1.25 on #s2 -> Ok("hit s2 at 320.0,30.0, trusted, dpr 1.25")
- ok scale 1.25: click by selector on #s3 -> Ok("hit s3 at 30.0,220.0, trusted, dpr 1.25")
- ok scale 1.25: click from screenshot pixels (38,275) / 1.25 on #s3 -> Ok("hit s3 at 30.0,220.0, trusted, dpr 1.25")
- ok scale 1.25: click by selector on #s4 -> Ok("hit s4 at 320.0,220.0, trusted, dpr 1.25")
- ok scale 1.25: click from screenshot pixels (400,275) / 1.25 on #s4 -> Ok("hit s4 at 320.0,220.0, trusted, dpr 1.25")
- ok scale 1.5: WebView2 applied 1.5, page sees devicePixelRatio 1.5, viewport 702x374 css px
- ok scale 1.5: screenshot is 1053 px wide = viewport x 1.500 (device pixels, not css px)
- ok scale 1.5: click by selector on #s1 -> Ok("hit s1 at 30.0,30.0, trusted, dpr 1.5")
- ok scale 1.5: click from screenshot pixels (45,45) / 1.50 on #s1 -> Ok("hit s1 at 30.0,30.0, trusted, dpr 1.5")
- ok scale 1.5: click by selector on #s2 -> Ok("hit s2 at 320.0,30.0, trusted, dpr 1.5")
- ok scale 1.5: click from screenshot pixels (480,45) / 1.50 on #s2 -> Ok("hit s2 at 320.0,30.0, trusted, dpr 1.5")
- ok scale 1.5: click by selector on #s3 -> Ok("hit s3 at 30.0,220.0, trusted, dpr 1.5")
- ok scale 1.5: click from screenshot pixels (45,330) / 1.50 on #s3 -> Ok("hit s3 at 30.0,220.0, trusted, dpr 1.5")
- ok scale 1.5: click by selector on #s4 -> Ok("hit s4 at 320.0,220.0, trusted, dpr 1.5")
- ok scale 1.5: click from screenshot pixels (480,330) / 1.50 on #s4 -> Ok("hit s4 at 320.0,220.0, trusted, dpr 1.5")
- ok scale 2: WebView2 applied 2, page sees devicePixelRatio 2, viewport 527x280 css px
- ok scale 2: screenshot is 1054 px wide = viewport x 2.000 (device pixels, not css px)
- ok scale 2: click by selector on #s1 -> Ok("hit s1 at 30.0,30.0, trusted, dpr 2")
- ok scale 2: click from screenshot pixels (60,60) / 2.00 on #s1 -> Ok("hit s1 at 30.0,30.0, trusted, dpr 2")
- ok scale 2: click by selector on #s2 -> Ok("hit s2 at 320.0,30.0, trusted, dpr 2")
- ok scale 2: click from screenshot pixels (640,60) / 2.00 on #s2 -> Ok("hit s2 at 320.0,30.0, trusted, dpr 2")
- ok scale 2: click by selector on #s3 -> Ok("hit s3 at 30.0,220.0, trusted, dpr 2")
- ok scale 2: click from screenshot pixels (60,440) / 2.00 on #s3 -> Ok("hit s3 at 30.0,220.0, trusted, dpr 2")
- ok scale 2: click by selector on #s4 -> Ok("hit s4 at 320.0,220.0, trusted, dpr 2")
- ok scale 2: click from screenshot pixels (640,440) / 2.00 on #s4 -> Ok("hit s4 at 320.0,220.0, trusted, dpr 2")
- ok panel bounds: logical 301,151 641x421 -> physical 376,189 801x526 at scale 1.25 (odd sizes survive the conversion)
- note rule: CDP mouse coordinates are CSS px of the page viewport; screenshots are device px; panel bounds are logical px. Divide screenshot pixels by (png width / innerWidth).
- note limit: real OS scaling changes (dragging the window between monitors with different scales) were simulated, not performed; ShouldDetectMonitorScaleChanges stays on in production

## 5. screenshots while hidden: PassWithWorkaround

- note baseline (visible): Some((802, 527)) px, 8625 bytes
- note webview.hide() (IsVisible = false): screenshot FAILED after 6012 ms: browser: CDP call failed: no answer from WebView2 in time (never call this from the UI thread)
- note hidden + captureScreenshot(fromSurface: false): FAILED after 6007 ms
- note hidden + Emulation.setFocusEmulationEnabled + Page.bringToFront: screenshot FAILED after 6005 ms: browser: CDP call failed: no answer from WebView2 in time (never call this from the UI thread)
- note visible but moved far off-screen (-20000,-20000): screenshot OK in 55 ms, Some((802, 527)) px, identical to the visible one: true
- note window minimised: screenshot OK in 49 ms, Some((802, 527)) px, identical to the visible one: true
- note BrowserPanel::hide() (parked off-screen, what the UI uses): screenshot OK in 40 ms, Some((802, 527)) px, identical to the visible one: true
- note UI left the Browser route (React hid the view): screenshot OK in 44 ms, Some((500, 375)) px, identical to the visible one: false
- ok the product's hide (parked off-screen) keeps screenshots working, also after React hid the view
- ok screenshots work while the view is visible but parked off-screen
- work park the view off-screen instead of hiding it when the agent needs a screenshot while the pane is closed; or reveal first, as Electron does

## 6. cross-origin iframes: Pass

- ok Target.setAutoAttach(flatten) reported the iframe as its own target: url "", session 20A6480599066770A0B5AD26E2CB2AC6
- ok Runtime.evaluate inside the cross-site iframe read: "secret-in-iframe"
- ok DOM.getOuterHTML inside the iframe (session) works
- ok the parent page cannot read the iframe (cross-origin): "blocked"
- ok a click sent to the top-level page at 170,240 landed on #inner inside the iframe: Some(ClickLog { page: "frame", x: 70.0, y: 40.0, trusted: true, id: "inner", dpr: 1.25 })
- note Input.dispatchMouseEvent through the iframe's own session (frame-local coordinates): Some(ClickLog { page: "frame", x: 70.0, y: 40.0, trusted: true, id: "inner", dpr: 1.25 })
