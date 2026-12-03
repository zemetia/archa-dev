# Rendering — 05: PDF export (quality, size, background jobs)

← [RENDERING.md](../RENDERING.md) | [Blueprint INDEX](../INDEX.md) | Formats overview: [03 — Export](./03-export.md)

**Phase:** 9. Chromium stays the vector + text engine (Skia PDF in Chromium); everything around it is ours.

---

## Why it was 100 MB (measured 2026-12-02)

Owner's 6-page Sehati website (1440 px wide pages) printed to **110.7 MB in 22 s** with the old path (each page's standalone HTML, images base64-inlined, printed alone, joined with pdf-lib):

| Cause | Bytes |
|---|---|
| Photos stored as PNG (phone photos, AI renders) embedded **lossless** (Flate) | 99.1 MB of 108 MB images |
| Images at **native** resolution: effective 600–2160 dpi (4032×3024 shown 440 pt wide; 1080² avatars shown 36 pt) | 57.7 MB above 600 dpi |
| Same image re-embedded on every page (pages printed separately) | 21.4 MB duplicates |
| Text, vectors, fonts (already fine: subset fonts 0.06 MB) | ~2 MB |

Chromium passes a JPEG through **byte-identical** (cover crop or not) and dedups within one print; PNGs are decoded and re-deflated without predictors; filter blur / masks are rasterized at **300 dpi**; `backdrop-filter` is dropped (known gap).

## Pipeline

```
renderer  click Export → export.pdfSource (core: one HTML for all pages, asset images as file:// URLs)  ← snapshot
          → save dialog → JobQueue (2 at a time) → export:pdf {jobId, html, pages, path, settings}
main      hidden window loads the HTML once → MEASURE (every <img> / background image: box, fit, anchor,
          visible part after clipping, natural size) → ANALYZE (alpha, colour ratio per source)
          → planImage / chooseFormat (@archa/protocol, tested) → ENCODE in the page process (crop, halving
          resample, JPEG / PNG / JPEG + alpha mask; OffscreenCanvas.convertToBlob; 4 at once; cached)
          → SWAP (element draws exactly the visible part) → print page by page (progress, cancel)
          → optimizePdf → file(s) → OS notification
```

| Step | Rule |
|---|---|
| Downsample | Target = visible size in inches × preset dpi; only when the source is > `downsampleAbove` % sharper; never upsample |
| Crop | Parts outside the box (`cover`) and outside clipping frames / the page are cut before encoding |
| Format (auto) | Photo → JPEG; flat graphic (distinct colours / sample < 0.25) → PNG, unless PNG > k × JPEG (k 1.5 / 6 / 10 by quality); transparent photo whose element paints nothing else → **JPEG + PNG alpha mask** (CSS `mask-image`), else PNG |
| Keep original | Source already right (not downsampled, < 10 % cropped, same format, RGB) → file used untouched |
| Dedup | Same source + crop + size + format = one file; after printing, identical streams (bytes + dict) are kept once across pages |
| Effects | Rasters we did not encode (pixel size not ours) above `effectDpi` are resampled (area average, Flate; JPEG via nativeImage) |
| Compression | Lossless images repacked with PNG predictors (> 64 KB), content re-deflated at level 9, object streams + xref stream |
| Metadata / links | Strip Info/XMP (default) · drop Link annotations when links are off |
| Colour | Grayscale: CSS colours → luminance before print, images gray when encoded |
| Fonts | Subset only (Chromium). Full embed and text-to-outlines are a follow-up (need our own PDF text writer) |
| Cache | Encoded images in main memory (256 MB LRU), key = source path+size+mtime (or data-URL hash) + plan + settings |

## Presets (`PRESET_INFO`)

| Preset | Image dpi | JPEG Q | Effect dpi | Sehati 6 pages | Synthetic 6 pages (shadows, blur, PNG photos) |
|---|---|---|---|---|---|
| old exporter | native | lossless | 300 | 110.7 MB · 22.0 s | 380.6 MB · 53.5 s |
| Draft | 72 | 60 | 96 | 1.97 MB · 9.6 s | 0.88 MB · 4.8 s |
| **Standard** (default) | 150 | 80 | 150 | 5.98 MB · 7.5 s (cold 10–13 s) | 3.89 MB · 5.0 s |
| High | 220 | 88 | 220 | 8.55 MB · 7.2 s | 10.19 MB · 6.0 s |
| Print | 300 | 92 | 300 | 10.68 MB · 7.3 s | 13.60 MB · 5.1 s |

Downsample threshold 20 % for all. Text extracted from the new files is identical to the old; at 96 dpi pages match the old render except where the old one dropped text. Measured with `apps/desktop/scripts/pdf-bench.ts` (fixture: `pdf-fixture.ts`).

## App UI

- **Design → Export** (collapsed at the bottom when layers are selected, remembered per session; or opened via **File → Export…** / `Ctrl+Shift+E` with scope `All`), inline, no modal: format defaults to the last exported format this session (or PDF when frames are selected, PNG for non-frame layers). PDF shows a four-stop slider Draft → Print (arrows move stops), one line describing the stop, ≈ size, Pages (Selected / All / Range; never a red error at rest — empty selection switches to All), Output (one PDF / one per page), Advanced (image dpi, threshold, format, JPEG quality, effect dpi, fonts note, colour, metadata, links). Changing Advanced turns the slider to **Custom** (muted thumb between stops). Remembered per document (`localStorage archa.pdfExport.<docId>`).
- Estimate: `export.pdfEstimate` (headers only, never decodes) → `estimatePdfBytes`; within ±20 % of the real file on every preset of both fixtures. `sizeWarning` above 40 MB or lossless > 15 MB.
- Background jobs: `PdfJobsStack` bottom-right of the canvas; Queued / phase + page N of M / size + time with Open and Show in folder (auto-dismiss 8 s) / error + Retry; > 3 jobs collapse to a summary. Main sends a native notification on done and on failure; clicking opens the file.
- Menu and right-click *Export as PDF* queue a job with the document's last settings.

## Tests

`protocol/test/pdf-export.test.ts` (plan, format, presets, ranges, estimate) · `desktop/test/pdf-optimize.test.ts` (dedup, effect resample, predictors, placements, links, metadata, gray) · `desktop/test/job-queue.test.ts` (cap 2, cancel, failure + retry) · `host/test/pdf-estimate.test.ts` · `formats/test/html.test.ts` (multi-page source).

<!-- backlinks:start — generated by `node scripts/gen-backlinks.mjs`; do not edit by hand -->

---

**Linked from:** [APP_UI/04](../APP_UI/04-design-panel.md) · [RENDERING/03](./03-export.md)

**Code:** [`apps/desktop/scripts/pdf-bench.ts`](../../../apps/desktop/scripts/pdf-bench.ts) · [`apps/desktop/scripts/pdf-fixture.ts`](../../../apps/desktop/scripts/pdf-fixture.ts) · [`apps/desktop/src/main/index.ts`](../../../apps/desktop/src/main/index.ts) · [`apps/desktop/src/main/pdf/content.ts`](../../../apps/desktop/src/main/pdf/content.ts) · [`apps/desktop/src/main/pdf/gray.ts`](../../../apps/desktop/src/main/pdf/gray.ts) · [`apps/desktop/src/main/pdf/index.ts`](../../../apps/desktop/src/main/pdf/index.ts) · [`apps/desktop/src/main/pdf/optimize.ts`](../../../apps/desktop/src/main/pdf/optimize.ts) · [`apps/desktop/src/main/pdf/page-scripts.ts`](../../../apps/desktop/src/main/pdf/page-scripts.ts) · [`apps/desktop/src/preload/index.ts`](../../../apps/desktop/src/preload/index.ts) · [`apps/desktop/src/renderer/lib/job-queue.ts`](../../../apps/desktop/src/renderer/lib/job-queue.ts) · [`apps/desktop/src/renderer/lib/pdf-export.ts`](../../../apps/desktop/src/renderer/lib/pdf-export.ts) · [`apps/desktop/src/renderer/lib/store.ts`](../../../apps/desktop/src/renderer/lib/store.ts) · [`apps/desktop/src/renderer/ui/inspector/PdfExportPanel.tsx`](../../../apps/desktop/src/renderer/ui/inspector/PdfExportPanel.tsx) · [`apps/desktop/src/renderer/ui/PdfJobsStack.tsx`](../../../apps/desktop/src/renderer/ui/PdfJobsStack.tsx) · [`apps/desktop/test/export-panel.test.tsx`](../../../apps/desktop/test/export-panel.test.tsx) · [`apps/desktop/test/job-queue.test.ts`](../../../apps/desktop/test/job-queue.test.ts) · [`apps/desktop/test/pdf-optimize.test.ts`](../../../apps/desktop/test/pdf-optimize.test.ts) · [`packages/formats/src/export/html.ts`](../../../packages/formats/src/export/html.ts) · [`packages/formats/test/html.test.ts`](../../../packages/formats/test/html.test.ts) · [`packages/host/src/domains/export.ts`](../../../packages/host/src/domains/export.ts) · [`packages/host/src/pdf-estimate.ts`](../../../packages/host/src/pdf-estimate.ts) · [`packages/host/test/pdf-estimate.test.ts`](../../../packages/host/test/pdf-estimate.test.ts) · [`packages/protocol/src/pdf-export.ts`](../../../packages/protocol/src/pdf-export.ts) · [`packages/protocol/src/rpc.ts`](../../../packages/protocol/src/rpc.ts) · [`packages/protocol/test/pdf-export.test.ts`](../../../packages/protocol/test/pdf-export.test.ts)
<!-- backlinks:end -->
