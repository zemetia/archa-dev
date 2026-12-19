# Browser

← [Blueprint INDEX](./INDEX.md)

**Phase:** 11 (pulled forward). Code: `apps/desktop/src/main/browser.ts` (engine), `main/browser-page.ts` (in-page library), `main/browser-image.ts` (images), `main/browser-url.ts`, `core-host/main-bridge.ts`, `renderer/ui/BrowserPanel.tsx`, `packages/protocol/src/browser.ts` (schema + agent doc).

An in-app Chromium browser that agents drive and the person watches live, beside the canvas. Agents use it to study reference sites, check a running app (`localhost`), and compare a build with the design. Reading a whole page into files and importing it as layers: [05 — Capture](./BROWSER/05-capture.md) (`capture`, `import_capture`, `source`, own tab per session).

---

## Process Path

```
agent ─MCP browser {doc}─► archa mcp ─socket─► core host  'agent.browser' {docId}  (zod, activity log; docId → project)
                                            │ parentPort {type:'browser', id, agent, project, cmd}
                                            ▼
                                   main  windowForProject → that window's BrowserManager ── CDP (webContents.debugger) ──► WebContentsView tabs
                                            │ 'browser:state' / 'browser:reveal'          ▲ setBounds
                                            ▼                                            │
                                   renderer BrowserPanel ── 'browser:bounds' ────────────┘
```

| Rule | Why |
|---|---|
| Pages live in **main**, not the core host or renderer | Only main can own `WebContentsView`s; the core host stays Electron-UI free |
| Main validates bridge requests with `browserCommandSchema`; renderer IPC with small zod schemas | Hard constraint 4 |
| Every agent action goes through CDP (`Input.*`, `Page.captureScreenshot`, `Runtime.evaluate`) | Trusted input events, exact screenshots, one code path |
| One `BrowserManager` per window; an agent call goes to the window of its document's project | [Sessions](#sessions) |
| Pages run in session `persist:archa-browser`, `sandbox`, no preload, no node | Browsed sites are untrusted; sign-ins persist between runs |
| Permissions denied except clipboard write + fullscreen; `window.open` → new tab | No surprise prompts or pop-up windows |
| UA drops the `Electron/x` and app tokens | Some sites block unknown browsers |
| Bridge timeout 90 s; page load 30 s; `wait` max 60 s; screenshot 15 s | A stuck page never hangs the agent |

---

## Sessions

**The session is the window** (a project folder, or the public window; blueprint ENTRY_POINTS/01). Document tabs inside a window share its pane, the same as the person sees them; agent runs inside it still get their own tab each (`owner`). Reported by the owner: working in window B, the agent's browser opened in window A, because there was one browser bound to the first window.

| Rule | Why |
|---|---|
| `BrowserHub` holds one `BrowserManager` per window: its own tabs, bounds, agent pill, emulation | Nothing is shared that could show or drive another window's pages |
| `browser` takes `doc` (default the run's `ARCHA_DOC_ID`); the host sends the document's **project** with the call; main picks the window with `windowForProject` | The agent works on a document, and a document belongs to one window |
| No window for that project → error ("open it, then retry"); never another project's window | Wrong routing is worse than a refusal |
| `browser:reveal` / state / toggle go only to the owning window; renderer IPC (`bounds`, `state`, `ui`) resolves the manager from the sender | The pane in B shows B's tabs only |
| Window closes → its tabs are closed (`BrowserHub.release`) | No orphan pages or CDP sessions |
| Sign-ins stay shared and on disk: every window's tabs use `persist:archa-browser` (`browser-partition.ts`); cookies + storage are flushed on window close and quit | One login for all windows and restarts (cookies, localStorage, IndexedDB, cache); isolation is of tabs, not cookies. Probed: set in run 1, read in run 2 |

---

## Visibility

- The view is a native layer **over** the DOM. The renderer reports the pane's placeholder rect; main positions the active tab there. `null` bounds hide it (pane closed, Settings dialog open).
- An agent call while the pane is closed sends `browser:reveal`; the renderer opens the pane and main waits up to 4 s for bounds (hidden views do not paint, so screenshots would hang).
- Nothing DOM-based can be drawn over the page. Agent status is shown in the toolbar (pill) and as a 2 px agent-colour ring (the view shrinks by 2 px).
- Click ripples are drawn **inside** the page by the page library.

---

## Agent Tool — `browser`

One tool, `action` enum, flat input (`browserInputShape`). Doc text: `BROWSER_TOOL_DOC`.

| Action | Does |
|---|---|
| `open` `back` `forward` `reload` | Navigate; `open` creates a tab if none |
| `search` | Google (`kind: web`) → top 10 hits with refs; Google Images (`kind: images`, `udm=2`) → the `images` list |
| `snapshot` | Text tree (landmarks, headings, text, interactive elements with `[ref=eN]`); scoped by target; `interactiveOnly`, `viewportOnly`; capped at 700 lines / 30k chars |
| `screenshot` | Viewport, `fullPage` (≤ 8000 px tall), or one element; `labels` draws refs (set-of-marks) and lists them |
| `source` | `what: dom` (rendered, paged in the page) · `raw` (server HTML) · `css` · `js` (list, or one by `url`) · `network` (requests since the page loaded, from `Network.*` events) |
| `click` `hover` `drag` | CDP mouse at the target centre (scrolled into view); warns when another element covers the point |
| `type` `press` | `Input.insertText` / `dispatchKeyEvent`; `clear`, `submit`; combos like `Control+a`, `Mod+k` |
| `scroll` | Wheel at a point (`dx`/`dy`), `edge`, or target into view; reports scroll before → after |
| `select` `upload` | `<select>` by value or label; `DOM.setFileInputFiles` (absolute paths) |
| `wait` | Selector/text appears (or `gone`), or `ms` |
| `evaluate` | `Runtime.evaluate` (`replMode`, promises awaited) → JSON |
| `element` | Computed styles, box, `outerHTML` (refs stripped) |
| `images` | `<img>`, video posters, CSS backgrounds ≥ `minSize` (48) px: ref, file px, shown px, alt, URL (data: URLs shortened); max 80 |
| `download` | Save a picture → [Images](#images); replies with the path and a ≤ 768 px preview |
| `console` | Console, exceptions, failed loads, dialogs; since last read or `all` |
| `resize` | `Emulation.setDeviceMetricsOverride` (+ touch for `mobile`); `reset` |
| `tabs` | `list` / `new` / `switch` / `close` |
| `cdp` | Raw CDP command — escape hatch |

**Targets:** `ref` (from snapshot, stored in a page-side map, attr `data-archa-ref`) › `selector` (searches open shadow roots) › `text` (visible text, interactive elements first) › `x`,`y` viewport CSS px.

**Interactive detection:** ARIA/implicit roles, `contenteditable`, `onclick`, `tabindex ≥ 0`, and the topmost `cursor: pointer` element (catches framework click handlers on `div`s).

## Images

Research and real pictures without shell or Python: `search {kind:"images"}` → `screenshot` → click a thumbnail → `images` → `download` or `place_image`.

| Rule | Why |
|---|---|
| Fetched in main with `session(persist:archa-browser).fetch`, `Referer` = the tab URL | Same cookies and hotlink rules as the page the agent sees |
| Source: http(s), `data:`, `file:`/absolute path, or a target (`img` src, video poster, `<image>`, CSS background); `capture: true` = element screenshot | Covers canvas, CSS art and formats that will not decode |
| Type sniffed from bytes; HTML is refused with "open it and run images" | Servers lie; agents paste page URLs |
| Saved to `path` (file or folder) or `ARCHA_HOME/downloads`; never overwrites (`-2`, `-3`…); 30 MB, 30 s limits | The person can find every file |
| Canvas copy: PNG/JPEG as-is up to 2048 px, else resized (JPEG stays JPEG, the rest PNG); WebP/GIF/AVIF/BMP decoded in a hidden blank page; SVG kept as SVG | Same ceiling as a pasted image; nativeImage only knows PNG/JPEG |
| URL-only `download` does not open the pane | Nothing to watch |
| `agent.browser` drops the canvas copy; only `agent.placeImage` uses it | Megabytes never reach the model |

`place_image` → `agent.placeImage` → bridge `download` → `AgentExecutor.placeImage`: the data URL is handed over by key (not in the snippet), the node lands at 800 px longest side (or the given width/height, aspect kept), on an empty spot of the page or in `parent`; reply = execute contract + `Saved file`.

## Reply Contract

Every reply steers the next step, like `execute` ([MCP/03](./MCP/03-response-contract-lint.md)):

- What happened, with the target described as `role "name" [ref]`.
- `Navigated → url · "title"` when the URL changed.
- `New page errors/dialogs (N)` since the last reply (max 5 shown).
- Screenshots: size in CSS px and the image→page scale, so coordinates map back to `click {x, y}`.
- Errors say what to do: stale ref → "call snapshot again"; timeout → "snapshot or screenshot".
- JS dialogs are auto-accepted (a native dialog would block the agent) and reported.

---

## Person UI

Title bar globe button / `Ctrl+Shift+B` toggles the pane (right of the canvas). It opens at its minimum, 360 px (`BROWSER_MIN_WIDTH`), and drags only wider (→ window − 640). The page is a native view laid over a placeholder: the renderer reports the placeholder's rect every frame when it changes, so the page follows the pane when side panels slide it sideways (a ResizeObserver alone misses moves). Tab strip, back/forward/reload-stop, address bar (non-addresses become a web search), emulated-viewport badge, DevTools (detached).

## Surfaces

| Surface | Entry |
|---|---|
| MCP | `browser` tool in `apps/cli/src/mcp.ts`; allowed in launched runs (`MCP_TOOLS`) |
| CLI | `archa browser <action> '<json>' [--out shot.png]` → [CLI](./CLI.md) parity |
| Activity | `Browser · <action> <detail>` with the agent as author |

## Limits

- Needs the app window: no headless browser. A headless `archa mcp` (no app running) answers `browser` / `place_image` with an error saying so.
- Cross-origin iframes are listed, not traversed — use `cdp`.
- Native HTML5 drag-and-drop needs `cdp Input.dispatchDragEvent`; `drag` is pointer-based.
- A project with no open window cannot be browsed for (open the project first). Two public windows: the focused one wins.

<!-- backlinks:start — generated by `node scripts/gen-backlinks.mjs`; do not edit by hand -->

---

**Linked from:** [CLAUDE.md](../../CLAUDE.md) · [MCP/01](./MCP/01-transports-tools.md)

**Code:** [`apps/desktop/src/core-host/main-bridge.ts`](../../apps/desktop/src/core-host/main-bridge.ts) · [`apps/desktop/src/main/browser-hub.ts`](../../apps/desktop/src/main/browser-hub.ts) · [`apps/desktop/src/main/browser-image.ts`](../../apps/desktop/src/main/browser-image.ts) · [`apps/desktop/src/main/browser-page.ts`](../../apps/desktop/src/main/browser-page.ts) · [`apps/desktop/src/main/browser-partition.ts`](../../apps/desktop/src/main/browser-partition.ts) · [`apps/desktop/src/main/browser-url.ts`](../../apps/desktop/src/main/browser-url.ts) · [`apps/desktop/src/main/browser.ts`](../../apps/desktop/src/main/browser.ts) · [`apps/desktop/src/main/index.ts`](../../apps/desktop/src/main/index.ts) · [`apps/desktop/src/preload/index.ts`](../../apps/desktop/src/preload/index.ts) · [`apps/desktop/src/renderer/lib/store.ts`](../../apps/desktop/src/renderer/lib/store.ts) · [`apps/desktop/src/renderer/ui/BrowserPanel.tsx`](../../apps/desktop/src/renderer/ui/BrowserPanel.tsx) · [`apps/desktop/test/browser-hub.test.ts`](../../apps/desktop/test/browser-hub.test.ts) · [`apps/desktop/test/browser-images.test.ts`](../../apps/desktop/test/browser-images.test.ts) · [`apps/desktop/test/browser-partition.test.ts`](../../apps/desktop/test/browser-partition.test.ts) · [`apps/desktop/test/browser.test.ts`](../../apps/desktop/test/browser.test.ts) · [`packages/host/src/domains/browser.ts`](../../packages/host/src/domains/browser.ts) · [`packages/mcp/src/execute.ts`](../../packages/mcp/src/execute.ts) · [`packages/mcp/src/server.ts`](../../packages/mcp/src/server.ts) · [`packages/protocol/src/browser.ts`](../../packages/protocol/src/browser.ts) · [`packages/protocol/src/rpc.ts`](../../packages/protocol/src/rpc.ts)
<!-- backlinks:end -->
