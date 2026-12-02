/*
 * PDF export benchmark (dev only, not shipped — blueprint RENDERING/05). Exports top-level frames of a
 * .archa file with the app's exporter, old path and every preset, and prints size + time as JSON lines.
 *   npx esbuild apps/desktop/scripts/pdf-bench.ts --bundle --platform=node --format=cjs --external:electron --outfile=<tmp>/bench.cjs
 *   node_modules/electron/dist/electron <tmp>/bench.cjs -- <file.archa> <out-dir> [name prefixes…]
 * Without names it lists the frames.
 */
import { readFileSync, statSync } from 'node:fs';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { app, BrowserWindow } from 'electron';
import { PDFDocument } from 'pdf-lib';
import { ArchaDocument } from '@archa/core';
import { decodeArcha, exportHtmlPages, exportHtmlStandalone } from '@archa/formats';
import { DEFAULT_PDF_SETTINGS, estimatePdfBytes, PDF_PRESETS, withPreset } from '@archa/protocol';
import { assetDirFor, assetFile, inlineData } from '@archa/protocol/node';
import { pdfEstimate } from '../../../packages/host/src/pdf-estimate';
import { exportPdf } from '../src/main/pdf';

app.disableHardwareAcceleration();
app.on('window-all-closed', () => {}); // the exporter's hidden windows close one by one; keep running

/** The exporter before RENDERING/05: each page's standalone HTML (base64 images) printed alone, joined with pdf-lib. */
async function oldExport(pages: Array<{ html: string; width: number; height: number }>, out: string) {
  const dir = await mkdtemp(join(tmpdir(), 'archa-pdf-old-'));
  const printed: Uint8Array[] = [];
  for (const [i, { html, width, height }] of pages.entries()) {
    const file = join(dir, `page-${i}.html`);
    await writeFile(file, html.replace('</head>', `<style>@page { size: ${width}px ${height}px; margin: 0; } html, body { width: ${width}px; height: ${height}px; overflow: hidden; }</style>\n</head>`));
    const win = new BrowserWindow({ show: false, width: Math.ceil(width), height: Math.ceil(height) });
    await win.loadFile(file);
    await win.webContents.executeJavaScript('document.fonts.ready.then(() => true)', true);
    printed.push(await win.webContents.printToPDF({ printBackground: true, preferCSSPageSize: true, margins: { top: 0, bottom: 0, left: 0, right: 0 } }));
    win.destroy();
  }
  const merged = await PDFDocument.create();
  for (const bytes of printed) { const src = await PDFDocument.load(bytes); for (const p of await merged.copyPages(src, src.getPageIndices())) merged.addPage(p); }
  await writeFile(out, await merged.save());
  await rm(dir, { recursive: true, force: true });
}

app.whenReady().then(async () => {
  process.on('unhandledRejection', (e) => { console.error(e); app.exit(1); });
  const [file, outDir, ...names] = process.argv.slice(process.argv.indexOf('--') + 1);
  const data = decodeArcha(readFileSync(file!));
  const assetDir = assetDirFor(file!, data.meta.id);
  const doc = new ArchaDocument(data, 0);
  const tops = doc.children(doc.pages[0]!.rootId).filter((n) => n.type === 'frame');
  if (!names.length) { for (const n of tops) console.log(`${n.name}\t${n.width}x${n.height}`); app.quit(); return; }
  const ids = names.map((nm) => tops.find((n) => n.name.startsWith(nm))!.id);
  const only = process.env.BENCH_ONLY?.split(',');

  if (!only || only.includes('old')) {
    const t0 = performance.now();
    const inlined = new ArchaDocument(inlineData(assetDir, doc.toData()), 0);
    const pages = ids.map((id) => ({ html: exportHtmlStandalone(inlined, id), width: doc.require(id).width, height: doc.require(id).height }));
    const out = join(outDir!, 'old.pdf');
    await oldExport(pages, out);
    console.log(JSON.stringify({ preset: 'old', bytes: statSync(out).size, ms: Math.round(performance.now() - t0) }));
  }
  for (const preset of [...PDF_PRESETS, 'standard-warm' as const]) {
    if (only && !only.includes(preset)) continue;
    const t0 = performance.now();
    const src = exportHtmlPages(doc, ids, { resolveAsset: (s) => { const f = assetFile(assetDir, s); return f ? pathToFileURL(f).href : s; } });
    const settings = withPreset(DEFAULT_PDF_SETTINGS, preset === 'standard-warm' ? 'standard' : preset);
    const path = join(outDir!, `${preset}.pdf`);
    let last = '';
    const trace = (p: { phase: string; done: number; total: number }) => { if (process.env.BENCH_TRACE && p.phase !== last) { console.log(`  ${p.phase} at ${Math.round(performance.now() - t0)} ms`); last = p.phase; } };
    const r = await exportPdf({ ...src, path, settings, title: doc.meta.name }, trace, () => false);
    console.log(JSON.stringify({ preset, bytes: r.bytes, estimate: estimatePdfBytes(pdfEstimate(doc, ids, assetDir), settings), ms: Math.round(performance.now() - t0) }));
  }
  app.quit();
});
