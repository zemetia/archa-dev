# Rendering — 01: CanvasKit Pipeline

← [RENDERING.md](../RENDERING.md) | [Blueprint INDEX](../INDEX.md) | [02 — Layers →](./02-layers-hit-testing.md)

**Phase:** 1 (headless), 2 (app). Code: `packages/render/src/`.

> **Current state (MVP):** `packages/render` ships a **Canvas2D backend** (`draw.ts`, `scene.ts`) with a per-frame bitmap cache (`cache.ts`). The `drawNode(ctx, doc, node)` contract below is kept so CanvasKit can replace it without touching callers. Skia-in-WASM is confirmed as the target by [REFERENCE.md](../REFERENCE.md).

---

## Package Layout

```
packages/render/src/
├── index.ts            createRenderer, exportImage, exportSvg, exportPdf
├── engine/             CanvasKit loader (browser + node), surface factory (WebGL, CPU)
├── draw/               one file per node type: frame.ts, text.ts, path.ts, ...
├── paint/              fills, strokes, effects (shadow, blur), blend, image fills
├── text/               paragraph builder, font manager, fallback chain
├── tiles/              → CACHE/02
├── cache/              L3, L4
├── worker.ts           render worker entry
└── node.ts             headless entry for CLI/MCP (canvaskit-wasm in Node)
```

---

## Surfaces

| Context | Surface | Fallback |
|---|---|---|
| Renderer content layer | WebGL2 via `MakeWebGLCanvasSurface` | CPU surface (`ARCHA_NO_GPU`, blocklisted drivers) |
| Render worker | OffscreenCanvas WebGL | CPU |
| Node (CLI, MCP, tests) | CPU raster surface | — |

---

## Draw Order per Node

```
save → transform (x, y, rotation) → opacity / blend layer (only if needed)
  → clip (frame.clip)
  → fills (in order) → children (frames, groups) → strokes (inside/center/outside) → effects
restore
```

- Effects that need a layer (blur, layer blur, opacity < 1 with children) use `saveLayer` — and mark the node "expensive" → L4 bitmap cache.
- Images: decoded once per mip level from the asset store; never decode at full resolution beyond the zoom need.

**Canvas2D backend today:** `polygon` and `path` draw through `polygonPoints` / `viewBoxMatrix` (`packages/core/src/shapes.ts`, shared with SVG export). `stroke.dash` (`solid`/`dashed`/`dotted`) uses `setLineDash` along the stroke path (`round` caps for dotted). `image` decodes once per `src` (`packages/render/src/images.ts`); `crop` slices the source rect before `fit`, `flipX`/`flipY` mirrors inside the box, and `filters` applies `imageFilterCss` (with `blur` scaled by `deviceScale`). Drawing a not-yet-decoded image paints a placeholder and the canvas repaints on load; one-shot renders (`renderNodePng`) wait for decode. `embed` draws a placeholder card with optional `drop-shadow` (what exports and agent screenshots see); the app lays a sandboxed `<webview>` over every visible embed, including inside frames/slides (`canvas/EmbedLayer.tsx`, partition `persist:archa-embed`, guarded in main by `will-attach-webview`), applying `effects` (`boxShadow`, `filter`) and exporting `reloadEmbed(id)`. The live page sits **above** the canvas, so nodes drawn over an embed are hidden behind it. The node is the page itself: the link is asked once (new pages start empty, Phone 390 × 844), scrollbars are hidden by injected CSS, wheel scrolls (`sendInputEvent`), and double-click enters it. The toolbar snaps to Phone / Tablet / Desktop and saves JPG screenshots via `main/embed-shot.ts` (`wide` = 1440 × 900, `object` = as shown).

---

## Text

| Rule | Detail |
|---|---|
| Shaping | CanvasKit `ParagraphBuilder`; results cached in L2 |
| Fonts | Loaded from asset store / system / Google Fonts download into `~/.archadev/cache/fonts/`. **Built:** 16 OFL families ship with the app (`scripts/gen-fonts.mjs` → `renderer/lib/bundled-fonts.ts` + `protocol/src/fonts.ts`, registered under their real names); `render/src/fonts.ts` requests each face the canvas draws with and repaints when it arrives; one-shot renders wait for their faces |
| Missing font | Fallback stack + soft issue `text/font-missing` |
| Glass (built) | `background-blur` redraws what is under the shape blurred, then the fills on top: it needs a see-through fill (lint `effect/blur-hidden`). Input shorthands `backdropBlur` / `backdropFilter` / `blur` / `filter` → effects (`factory.ts`) |
| Paints (built) | `render/src/paint.ts`: CSS-angle linear gradients (`linearGradientLine`, shared with SVG export), elliptical radial gradients (unit circle in a scaled space), image patterns placed like `fit`; text runs shift the paint so a gradient spans the whole text box. Rich-text pieces share a baseline |
| Editing | DOM `contenteditable` mirror on the overlay layer; committed as one transaction on blur/Enter |

---

## Headless Parity

The same `draw/` code runs in all contexts. Golden-image tests render fixtures in Node and compare with the app's renders captured by Playwright (tolerance 0.1%) to catch divergence (fonts, GPU vs CPU AA).

---

## Rules

| # | Rule |
|---|---|
| 1 | `draw/*` functions are pure: `(canvas, node, resolved, ctx) → void`. No document access beyond `ctx` |
| 2 | Resolved values come from the core (variables already resolved) — render never resolves variables |
| 3 | Free every CanvasKit object (`.delete()`); `using`/helper `withPaint()` enforced by lint rule |
| 4 | No per-frame allocations in hot paths; reuse paints and paths |

<!-- backlinks:start — generated by `node scripts/gen-backlinks.mjs`; do not edit by hand -->

---

**Linked from:** [ARCHITECTURE/01](../ARCHITECTURE/01-processes.md) · [REFERENCE](../REFERENCE.md)

**Code:** [`apps/desktop/src/main/embed-shot.ts`](../../../apps/desktop/src/main/embed-shot.ts) · [`apps/desktop/src/renderer/canvas/Canvas.tsx`](../../../apps/desktop/src/renderer/canvas/Canvas.tsx) · [`apps/desktop/src/renderer/canvas/EmbedLayer.tsx`](../../../apps/desktop/src/renderer/canvas/EmbedLayer.tsx) · [`apps/desktop/src/renderer/canvas/TextEditor.tsx`](../../../apps/desktop/src/renderer/canvas/TextEditor.tsx) · [`apps/desktop/src/renderer/lib/bundled-fonts.ts`](../../../apps/desktop/src/renderer/lib/bundled-fonts.ts) · [`apps/desktop/src/renderer/lib/fonts.ts`](../../../apps/desktop/src/renderer/lib/fonts.ts) · [`packages/core/src/shapes.ts`](../../../packages/core/src/shapes.ts) · [`packages/protocol/src/fonts.ts`](../../../packages/protocol/src/fonts.ts) · [`packages/render/src/draw.ts`](../../../packages/render/src/draw.ts) · [`packages/render/src/fonts.ts`](../../../packages/render/src/fonts.ts) · [`packages/render/src/paint.ts`](../../../packages/render/src/paint.ts) · [`packages/render/src/scene.ts`](../../../packages/render/src/scene.ts) · [`packages/render/src/text.ts`](../../../packages/render/src/text.ts) · [`scripts/gen-fonts.mjs`](../../../scripts/gen-fonts.mjs)
<!-- backlinks:end -->
