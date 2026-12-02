import { createHash } from 'node:crypto';
import { statSync } from 'node:fs';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { basename, dirname, extname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { BrowserWindow, nativeImage } from 'electron';
import { chooseFormat, graphicPngLimit, keepsOriginal, planImage, type EncodeFormat, type ImageFit, type ImagePlan, type PdfSettings, type PixelStats, type Rect, type Size } from '@archa/protocol';
import { grayCss } from './gray';
import { optimizePdf } from './optimize';
import { ANALYZE, ENCODE, MEASURE, SWAP, showPage } from './page-scripts';

/*
 * PDF export (blueprint RENDERING/05). Chromium stays the vector + text engine: text is real text with
 * subset fonts, shapes are vector. Around it:
 *   load the whole multi-page HTML once → measure every image use → plan (crop to visible, downsample
 *   to the preset dpi, JPEG for photos / PNG for transparency) → encode in the page's renderer process
 *   (cached across exports) → swap → print each page (progress + cancel between pages) → optimize
 *   (dedup, effect rasters, compression, metadata).
 */

export type PdfJob = { html: string; pages: Array<{ name: string; width: number; height: number }>; path: string; settings: PdfSettings; title?: string };
export type PdfProgress = { phase: 'load' | 'images' | 'page' | 'finish'; done: number; total: number };
export type PdfResult = { files: string[]; bytes: number; ms: number };
export class PdfCancelled extends Error { constructor() { super('Export cancelled'); } }

type Usage = { uid: number; page: number; url: string; fit: ImageFit; box: Size; anchor: { x: number; y: number }; natural: Size; visible?: Rect; solo: boolean };

// Encoded images survive between exports while the source and settings are unchanged (derivable: memory only).
const CACHE_LIMIT = 256 * 1024 * 1024;
const encoded = new Map<string, Encoded>();
type Encoded = { parts: Uint8Array[]; format: EncodeFormat };
const statsCache = new Map<string, PixelStats>();
let cacheBytes = 0;
const sizeOf = (v: Encoded) => v.parts.reduce((n, p) => n + p.length, 0);
function remember(key: string, v: Encoded) {
  encoded.set(key, v);
  cacheBytes += sizeOf(v);
  for (const [k, old] of encoded) { if (cacheBytes <= CACHE_LIMIT) break; encoded.delete(k); cacheBytes -= sizeOf(old); }
}

/** Stable identity of a source: file path + size + mtime, or a hash of a data: URL. */
function sourceStamp(url: string): string {
  if (url.startsWith('file:')) {
    try { const st = statSync(fileURLToPath(url)); return `${url}|${st.size}|${st.mtimeMs}`; } catch { return url; }
  }
  return createHash('sha1').update(url).digest('hex');
}

const MIME: Record<string, string> = { '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.webp': 'image/webp', '.gif': 'image/gif', '.svg': 'image/svg+xml' };
const mimeOf = (url: string) => /^data:([^;,]+)/.exec(url)?.[1] ?? (url.startsWith('file:') ? MIME[extname(fileURLToPath(url)).toLowerCase()] : undefined) ?? 'application/octet-stream';

export async function exportPdf(job: PdfJob, onProgress: (p: PdfProgress) => void, cancelled: () => boolean): Promise<PdfResult> {
  const t0 = performance.now();
  const s = job.settings;
  const dir = await mkdtemp(join(tmpdir(), 'archa-pdf-'));
  const width = Math.ceil(Math.max(...job.pages.map((p) => p.width)));
  const win = new BrowserWindow({ show: false, width, height: 800, webPreferences: { sandbox: true, contextIsolation: true, nodeIntegration: false, offscreen: false } });
  const check = () => { if (cancelled()) throw new PdfCancelled(); };
  try {
    win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
    const file = join(dir, 'pages.html');
    await writeFile(file, s.color === 'gray' ? grayCss(job.html) : job.html);
    onProgress({ phase: 'load', done: 0, total: 1 });
    await win.loadFile(file);
    check();
    const usages = (await win.webContents.executeJavaScript(MEASURE, true)) as Usage[];
    check();

    // Plan every use; identical plans of one source share one encoded file.
    const knownSizes = new Set<string>();
    const stamps = new Map<string, string>();
    const planned: Array<{ u: Usage; plan: ImagePlan }> = [];
    for (const u of usages) {
      const mime = mimeOf(u.url);
      if (mime === 'image/svg+xml' || mime === 'image/gif') continue; // vector / animated: printed as they are
      const plan = planImage(u, s.imageDpi, s.downsampleAbove);
      if (!plan) continue;
      if (!stamps.has(u.url)) stamps.set(u.url, sourceStamp(u.url));
      planned.push({ u, plan });
      knownSizes.add(`${u.natural.w}x${u.natural.h}`);
    }
    const needStats = [...stamps.keys()].filter((url) => !statsCache.has(stamps.get(url)!));
    if (needStats.length) {
      const got = (await win.webContents.executeJavaScript(`${ANALYZE}(${JSON.stringify(needStats)})`, true)) as Record<string, PixelStats>;
      for (const [url, st] of Object.entries(got)) statsCache.set(stamps.get(url)!, st);
    }
    check();

    type Variant = { key: string; url: string; plan: ImagePlan; format: EncodeFormat; graphic: boolean; uids: Array<{ uid: number; dest: Rect }> };
    const variants = new Map<string, Variant>();
    for (const { u, plan } of planned) {
      const stats = statsCache.get(stamps.get(u.url)!);
      if (!stats) continue;
      const format = chooseFormat(stats, s.imageFormat, u.solo);
      if (keepsOriginal(plan, mimeOf(u.url), format, s.color)) continue;
      const c = plan.crop;
      const key = [stamps.get(u.url), Math.round(c.x), Math.round(c.y), Math.round(c.w), Math.round(c.h), plan.out.w, plan.out.h, format, format === 'jpeg' ? s.jpegQuality : 0, s.color].join('|');
      const v = variants.get(key) ?? { key, url: u.url, plan, format, graphic: format === 'png' && !stats.hasAlpha && s.imageFormat === 'auto', uids: [] };
      v.uids.push({ uid: u.uid, dest: plan.dest });
      variants.set(key, v);
      knownSizes.add(`${plan.out.w}x${plan.out.h}`);
    }
    const todo = [...variants.values()].filter((v) => !encoded.has(v.key));
    const total = variants.size;
    let done = total - todo.length;
    onProgress({ phase: 'images', done, total });
    for (let i = 0; i < todo.length; i += 8) {
      check();
      const batch = todo.slice(i, i + 8);
      const jobs = batch.map((v) => ({ url: v.url, crop: v.plan.crop, out: v.plan.out, format: v.format, quality: s.jpegQuality, gray: s.color === 'gray', ...(v.graphic ? { pngLimit: graphicPngLimit(s.jpegQuality) } : {}) }));
      const out = (await win.webContents.executeJavaScript(`${ENCODE}(${JSON.stringify(jobs)})`, true)) as Array<{ format: EncodeFormat; parts: Uint8Array[] } | null>;
      batch.forEach((v, k) => { const b = out[k]; if (b) remember(v.key, { parts: b.parts.map((x) => new Uint8Array(x)), format: b.format }); });
      done += batch.length;
      onProgress({ phase: 'images', done, total });
    }
    const swaps: Array<{ uid: number; url: string; mask?: string; dest: Rect }> = [];
    let n = 0;
    for (const v of variants.values()) {
      const hit = encoded.get(v.key);
      if (!hit) continue;
      const f = join(dir, `img-${n}.${hit.format === 'png' ? 'png' : 'jpg'}`);
      await writeFile(f, hit.parts[0]!);
      const m = hit.parts[1] ? join(dir, `img-${n}-mask.png`) : undefined;
      if (m) await writeFile(m, hit.parts[1]!);
      n++;
      for (const { uid, dest } of v.uids) swaps.push({ uid, url: pathToFileURL(f).href, ...(m ? { mask: pathToFileURL(m).href } : {}), dest });
    }
    if (swaps.length) await win.webContents.executeJavaScript(`${SWAP}(${JSON.stringify(swaps)})`, true);

    const printed: Uint8Array[] = [];
    for (const [i, p] of job.pages.entries()) {
      check();
      onProgress({ phase: 'page', done: i, total: job.pages.length });
      await win.webContents.executeJavaScript(showPage(i, p.width, p.height), true);
      printed.push(await win.webContents.printToPDF({ printBackground: true, preferCSSPageSize: true, margins: { top: 0, bottom: 0, left: 0, right: 0 } }));
    }
    check();
    onProgress({ phase: 'finish', done: 0, total: 1 });
    const opts = {
      title: job.title, stripMetadata: s.stripMetadata, links: s.links, effectDpi: s.effectDpi, abovePct: s.downsampleAbove, knownSizes,
      resizeJpeg: (bytes: Uint8Array, w: number, h: number) => nativeImage.createFromBuffer(Buffer.from(bytes)).resize({ width: w, height: h, quality: 'best' }).toJPEG(s.jpegQuality),
    };
    const files: string[] = [];
    let bytes = 0;
    if (s.output === 'per-page' && job.pages.length > 1) {
      const base = join(dirname(job.path), basename(job.path, extname(job.path)));
      for (const [i, part] of printed.entries()) {
        // biome-ignore lint/suspicious/noControlCharactersInRegex: strips characters Windows forbids in file names
        const name = job.pages[i]!.name.replace(/[<>:"/\\|?*\x00-\x1f]+/g, '-').trim() || `Page ${i + 1}`;
        const out = `${base} - ${String(i + 1).padStart(2, '0')} ${name}.pdf`;
        const { bytes: b } = await optimizePdf([part], { ...opts, title: job.pages[i]!.name });
        await writeFile(out, b);
        files.push(out);
        bytes += b.length;
      }
    } else {
      const { bytes: b } = await optimizePdf(printed, opts);
      await writeFile(job.path, b);
      files.push(job.path);
      bytes = b.length;
    }
    return { files, bytes, ms: Math.round(performance.now() - t0) };
  } finally {
    win.destroy();
    await rm(dir, { recursive: true, force: true });
  }
}
