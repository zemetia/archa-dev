# Browser — 05: Capture a web page, import it as layers

← [BROWSER.md](../BROWSER.md) | [Blueprint INDEX](../INDEX.md) | Tools: [MCP/01](../MCP/01-transports-tools.md)

**Built 2026-12-04.** Owner: an agent asked to copy https://axen.software/en said it had "no browser access" and only a subagent's text summary. Four causes, all fixed here:

| Cause | Fix |
|---|---|
| `browser` was only in Claude's `--allowedTools` / agy's tool list when the **current** message had a URL; follow-ups and the orchestrate lead lost it | `browser`, `capture`, `import_capture` are always there; `referenceUrls()` keeps every URL a thread named and the brief repeats them each turn ("Web references in this conversation: …") |
| A research worker's report was a paraphrase (cut at 2,400 chars) | Workers hand over raw material (URL, capture sections, quoted copy, values; 12,000 chars); the lead reads the **same cached capture** itself |
| No tool read a whole page | `capture` (below) |
| No HTML → canvas path | `import_capture` (below) |

## `capture { url, section?, part?, viewport?, offset?, refresh? }`

```
core host  agent.capture → CaptureBridge (parentPort 'capture') ──▶ main  capturePage(url)
main       two hidden BrowserWindows in parallel (partition persist:archa-capture, never the person's pane):
           desktop 1440×900 · mobile 390×844 (touch UA) → load → FREEZE_CSS (no animation) → SCROLL_THROUGH
           (lazy images, reveal-on-scroll) → CAPTURE_PAGE in the page (capture-page.ts) → JSON in 256 KB chunks
           mobile measures desktop's sections by element path (window.__archaSectionsAt) → section n = same content
           screenshot: viewport resized to page height, one capture per 16,000 px tile → full JPEG, preview JPEG,
           sections cropped out as PNG; assets (8 at a time) download while screenshots run
core host  copy into <name>-data/reference/web/<captureKey>/ (once per capturedAt) → reply text + inline images
```

Files per capture (`ARCHA_HOME/cache/captures/<host>-<hash>/`, a cache: deleting it only costs a re-capture; 24 h max age; one capture per URL at a time):

| File | What |
|---|---|
| `manifest.json` | URL, title, timings, per-viewport sections (name, element path, y, h, PNG), tokens, fonts, asset map |
| `page.html` · `page-mobile.html` | rendered DOM after JS |
| `styles.css` | every stylesheet (fetched) + inline `<style>` |
| `tokens.json` | colours by use (bg weighted by area, text by characters, borders), fonts, type scale, containers (centred max-widths), radii, gaps, `:root` CSS variables |
| `copy.json` | exact text per section in page order (`tag`, `text`, `href`) |
| `layout-desktop.json` · `layout-mobile.json` | box tree for import (below) |
| `desktop-full.jpg` · `mobile-full.jpg` · `*-preview.jpg` | whole page (tiles `-1`, `-2` past 16,000 px); small previews for the first look |
| `sections/<viewport>-NN-<name>.png` · `sections/desktop-NN.html` | section screenshots and section HTML |
| `assets/`, `assets/fonts/` | pictures (img, picture, video poster, CSS backgrounds, og:image, favicon) and @font-face files |

Reply parts: overview (default: tokens, section list with both y ranges and PNG paths, copy of every section, two previews), `section: n` (desktop + mobile PNG inline, full copy, section HTML), `part: copy | tokens | html | css | layout` (paged, 30,000 chars, `offset`). Colours are normalised by painting one pixel (`oklch()`, `color()` work; a parse loop over oklch took 16 s per page before).

Measured on axen.software/en (2026-12-04, this machine): **9.4 s** cold for both viewports, 11 sections each, 33 assets; **≈20 ms** from cache.

## `import_capture { url, section?, viewport?, x?, y?, name? }`

`captureToNodes` (`@archa/formats` `import/capture.ts`, pure, tested) turns the layout tree into one absolutely placed frame (1 CSS px = 1 unit): boxes that paint something → frames (fills incl. gradients and image backgrounds, uniform border → inside stroke, one-sided borders → thin rects, radius, box-shadow, backdrop blur, opacity, clip); paint-less wrappers are flattened; text blocks (only text + inline children) → one text node with spans for inline colour / weight / style; `<img>` → image node from the downloaded file; inline `<svg>` → vectors via `importSvg`; `<canvas>`/`<iframe>` are dropped (counted). Fonts map onto bundled families (`matchFontFamily`: `geistSans` → Geist). Links stay as `meta.href` (website export writes them back as `<a>`). `AgentExecutor.insertTree` inserts it with the normal execute reply (screenshot, issues).

## Agent rules

`turnBrief` (research turns) and the designer prompt: capture every named site before Plan+Build; never design a site from memory or a summary; use copy word for word; `import_capture` for 1:1; `compare(node, <section PNG>)` in Check. `read_guide("rebuild")` covers web pages first. Browser stays for what a capture cannot show (menus, hover, other pages) and now has `source { what: dom | raw | css | js | network }`; each agent session browses in its **own tab**, kept between turns. Browser and capture screenshots are saved on the chat step (`ChatMessage.images`, `WEB_TOOLS`) and shown under it.

## Limits

- Needs the app (hidden Chromium windows); headless `archa mcp` answers with an error.
- Pages behind a login use the capture partition's own cookies (not the browser pane's).
- Cross-origin iframes and `<canvas>` content are not in the layout tree (they are in the screenshots).
- Layout tree capped at 6,000 boxes (`truncated` in the manifest).

<!-- backlinks:start — generated by `node scripts/gen-backlinks.mjs`; do not edit by hand -->

---

**Linked from:** [AGENT_BRIDGE/06](../AGENT_BRIDGE/06-orchestrate.md) · [AGENT_BRIDGE/08](../AGENT_BRIDGE/08-reasoning.md) · [MCP/01](../MCP/01-transports-tools.md)

**Code:** [`apps/desktop/src/core-host/main-bridge.ts`](../../../apps/desktop/src/core-host/main-bridge.ts) · [`apps/desktop/src/main/capture-page.ts`](../../../apps/desktop/src/main/capture-page.ts) · [`apps/desktop/src/main/capture.ts`](../../../apps/desktop/src/main/capture.ts) · [`apps/desktop/src/main/index.ts`](../../../apps/desktop/src/main/index.ts) · [`packages/agents/src/agents.ts`](../../../packages/agents/src/agents.ts) · [`packages/agents/test/result-images.test.ts`](../../../packages/agents/test/result-images.test.ts) · [`packages/agents/test/thinking-stream.test.ts`](../../../packages/agents/test/thinking-stream.test.ts) · [`packages/formats/src/import/capture.ts`](../../../packages/formats/src/import/capture.ts) · [`packages/formats/test/capture-import.test.ts`](../../../packages/formats/test/capture-import.test.ts) · [`packages/formats/test/website.test.ts`](../../../packages/formats/test/website.test.ts) · [`packages/host/src/domains/capture.ts`](../../../packages/host/src/domains/capture.ts) · [`packages/host/test/capture.test.ts`](../../../packages/host/test/capture.test.ts) · [`packages/mcp/src/execute.ts`](../../../packages/mcp/src/execute.ts) · [`packages/protocol/src/capture.ts`](../../../packages/protocol/src/capture.ts) · [`packages/protocol/src/rpc.ts`](../../../packages/protocol/src/rpc.ts) · [`packages/protocol/src/storage.ts`](../../../packages/protocol/src/storage.ts)
<!-- backlinks:end -->
