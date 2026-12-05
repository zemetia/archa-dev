import { mkdir, readFile, stat, writeFile } from 'node:fs/promises';
import { dirname, extname, join, normalize, relative, sep } from 'node:path';
import { nativeImage, net } from 'electron';
import { zipSync } from 'fflate';
import type { WebsiteJob, WebsiteProgress, WebsiteResult } from '@archa/protocol';

/*
 * Export → Website, the part that needs Electron (blueprint RENDERING/06): pictures copied and shrunk to the
 * size they show at (×2 for sharp screens; opaque photos re-encoded as JPEG when that is smaller), web fonts
 * downloaded into assets/fonts, every file written into the chosen folder, and a .zip of it next to the folder.
 */

export class WebsiteCancelled extends Error { constructor() { super('Export cancelled'); } }

const MAX_SIDE = 4096;
const JPEG_QUALITY = 82;
const RASTER = new Set(['.png', '.jpg', '.jpeg', '.webp']);

/** A path inside the site folder (never outside it). */
function inside(dir: string, rel: string): string {
  const p = normalize(join(dir, rel));
  if (!p.startsWith(normalize(dir) + sep) && p !== normalize(dir)) throw new Error(`Refusing to write outside the export folder: ${rel}`);
  return p;
}

async function readSource(from: string): Promise<Buffer> {
  if (from.startsWith('data:')) {
    const m = /^data:[^;,]*(;base64)?,(.*)$/s.exec(from);
    if (!m) throw new Error('bad data: URL');
    return m[1] ? Buffer.from(m[2]!, 'base64') : Buffer.from(decodeURIComponent(m[2]!), 'utf8');
  }
  if (/^https?:/i.test(from)) { const r = await net.fetch(from); if (!r.ok) throw new Error(`${r.status} ${from}`); return Buffer.from(await r.arrayBuffer()); }
  return readFile(from);
}

/** True when every pixel is opaque (BGRA bitmap). Sampled on big images: an alpha edge shows up quickly. */
function opaque(img: Electron.NativeImage): boolean {
  const bmp = img.toBitmap();
  const step = bmp.length > 16_000_000 ? 16 : 4;
  for (let i = 3; i < bmp.length; i += step * 4) if (bmp[i]! < 255) return false;
  return true;
}

/** The picture at most `2 × shown` (capped), re-encoded when that saves bytes. Returns the bytes and the path it ends up at. */
export function optimizeImage(buf: Buffer, path: string, maxWidth: number, maxHeight: number): { data: Buffer; path: string } {
  const ext = extname(path).toLowerCase();
  if (!RASTER.has(ext)) return { data: buf, path };
  const img = nativeImage.createFromBuffer(buf);
  if (img.isEmpty()) return { data: buf, path };
  const { width, height } = img.getSize();
  const limitW = Math.min(MAX_SIDE, Math.max(1, Math.ceil(maxWidth * 2)));
  const limitH = Math.min(MAX_SIDE, Math.max(1, Math.ceil(maxHeight * 2)));
  const k = Math.min(1, limitW / width, limitH / height);
  const sized = k < 0.98 ? img.resize({ width: Math.max(1, Math.round(width * k)), height: Math.max(1, Math.round(height * k)), quality: 'best' }) : img;
  const candidates: Array<{ data: Buffer; path: string }> = [];
  if (opaque(sized)) candidates.push({ data: sized.toJPEG(JPEG_QUALITY), path: path.replace(/\.[^.]+$/, '.jpg') });
  if (ext !== '.webp' || k < 0.98) candidates.push({ data: ext === '.jpg' || ext === '.jpeg' ? sized.toJPEG(JPEG_QUALITY) : sized.toPNG(), path: ext === '.webp' ? path.replace(/\.webp$/, '.png') : path });
  const best = candidates.sort((a, b) => a.data.length - b.data.length)[0];
  return best && best.data.length < buf.length ? best : { data: buf, path };
}

/** Google Fonts CSS → local @font-face rules with the woff2 files saved in assets/fonts. */
async function localFonts(googleCss: string, dir: string): Promise<string> {
  // A desktop browser user agent makes Google serve woff2.
  const res = await net.fetch(googleCss, { headers: { 'User-Agent': 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36' } });
  if (!res.ok) throw new Error(`Google Fonts answered ${res.status}`);
  let css = await res.text();
  const urls = [...new Set([...css.matchAll(/url\((https:[^)]+)\)/g)].map((m) => m[1]!))];
  await mkdir(join(dir, 'assets', 'fonts'), { recursive: true });
  await Promise.all(urls.map(async (u, i) => {
    const r = await net.fetch(u);
    if (!r.ok) return;
    const name = `font-${i + 1}${extname(new URL(u).pathname) || '.woff2'}`;
    await writeFile(join(dir, 'assets', 'fonts', name), Buffer.from(await r.arrayBuffer()));
    css = css.split(u).join(`fonts/${name}`);
  }));
  return css;
}

export async function exportWebsite(job: Omit<WebsiteJob, 'jobId'>, onProgress: (p: Omit<WebsiteProgress, 'jobId'>) => void, cancelled: () => boolean): Promise<WebsiteResult> {
  const t0 = Date.now();
  const { dir, settings, source } = job;
  const check = () => { if (cancelled()) throw new WebsiteCancelled(); };
  await mkdir(dir, { recursive: true });
  const written = new Map<string, Buffer>();
  let saved = 0;

  // 1. Pictures, 4 at a time; a renamed one (PNG → JPG) is rewritten in the pages.
  const renames: Array<[string, string]> = [];
  let done = 0;
  const queue = [...source.assets];
  const worker = async () => {
    for (let a = queue.shift(); a; a = queue.shift()) {
      check();
      try {
        const raw = await readSource(a.from);
        const out = settings.optimizeImages ? optimizeImage(raw, a.path, a.maxWidth, a.maxHeight) : { data: raw, path: a.path };
        saved += Math.max(0, raw.length - out.data.length);
        if (out.path !== a.path) renames.push([a.path, out.path]);
        written.set(out.path, out.data);
      } catch { /* a missing picture leaves a broken image, not a failed export */ }
      onProgress({ phase: 'images', done: ++done, total: source.assets.length });
    }
  };
  await Promise.all(Array.from({ length: 4 }, worker));

  // 2. Fonts: local copies, or a stylesheet that imports Google Fonts.
  if (source.googleCss) {
    onProgress({ phase: 'fonts', done: 0, total: 1 });
    let css = `@import url("${source.googleCss}");\n`;
    if (settings.localFonts) { try { css = await localFonts(source.googleCss, dir); } catch { /* offline: keep the Google link */ } }
    written.set('assets/fonts.css', Buffer.from(css, 'utf8'));
    onProgress({ phase: 'fonts', done: 1, total: 1 });
  }

  // 3. Pages and stylesheet.
  for (const f of source.files) {
    let data = f.data;
    for (const [from, to] of renames) data = data.split(from).join(to);
    written.set(f.path, Buffer.from(data, 'utf8'));
  }
  check();
  let i = 0;
  for (const [rel, data] of written) {
    const target = inside(dir, rel);
    await mkdir(dirname(target), { recursive: true });
    await writeFile(target, data);
    onProgress({ phase: 'pages', done: ++i, total: written.size });
  }

  // 4. The .zip holds the folder as written (font files too).
  let zip: string | undefined;
  if (settings.zip) {
    check();
    onProgress({ phase: 'zip', done: 0, total: 1 });
    const entries: Record<string, Uint8Array> = {};
    const fontDir = join(dir, 'assets', 'fonts');
    for (const [rel, data] of written) entries[rel] = data;
    try {
      for (const name of await import('node:fs/promises').then((fs) => fs.readdir(fontDir))) {
        const rel = relative(dir, join(fontDir, name)).split(sep).join('/');
        if (!entries[rel]) entries[rel] = await readFile(join(fontDir, name));
      }
    } catch { /* no local fonts */ }
    zip = `${dir.replace(/[\\/]+$/, '')}.zip`;
    await writeFile(zip, zipSync(entries, { level: 6 }));
    onProgress({ phase: 'zip', done: 1, total: 1 });
  }
  let bytes = 0;
  for (const d of written.values()) bytes += d.length;
  onProgress({ phase: 'finish', done: 1, total: 1 });
  const index = join(dir, source.files.find((f) => f.path === 'index.html') ? 'index.html' : source.files[0]?.path ?? 'index.html');
  await stat(index);
  return { dir, index, zip, files: written.size, bytes, savedBytes: saved, ms: Date.now() - t0 };
}
