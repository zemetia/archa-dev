import { createHash } from 'node:crypto';
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { extname, join } from 'node:path';
import { BrowserWindow, nativeImage, session, type Session, type WebContents } from 'electron';
import { CAPTURE_VIEWPORTS, captureKey, type CaptureManifest, type CaptureViewportName, type CaptureSection } from '@archa/protocol';
import { paths } from '@archa/protocol/node';
import { CAPTURE_PAGE, FREEZE_CSS, SCROLL_THROUGH } from './capture-page';

/*
 * `capture` (blueprint BROWSER/05): a web page read into files an agent can design from. Desktop and mobile
 * load in parallel in their own hidden windows (never the person's browser pane); the result is cached per URL
 * in ARCHA_HOME/cache/captures/<key>/ — a derivable cache, the host copies what a document needs into its
 * <name>-data/reference/. One capture per URL runs at a time: a second caller waits for the first.
 */

const PARTITION = 'persist:archa-capture';
const MAX_AGE_MS = 24 * 60 * 60 * 1000;
const TILE = 16_000; // tallest single screenshot Chromium takes reliably; taller pages are captured in tiles
const MAX_PAGE = 40_000;
const ASSET_LIMIT = 15 * 1024 * 1024;
const ASSET_TOTAL = 120 * 1024 * 1024;
const MOBILE_UA = 'Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1';

const inflight = new Map<string, Promise<CaptureManifest>>();
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const slug = (s: string) => s.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40) || 'section';

export type CaptureProgress = (phase: string) => void;

/** The capture of `url` (cached unless `refresh`); its files live in `captureDir(url)`. */
export function capturePage(url: string, opts: { refresh?: boolean; onProgress?: CaptureProgress } = {}): Promise<CaptureManifest> {
  const key = captureKey(url);
  const running = inflight.get(key);
  if (running) return running;
  const p = (async () => {
    const dir = paths.capture(key);
    if (!opts.refresh) {
      const cached = await readManifest(dir);
      if (cached && Date.now() - Date.parse(cached.capturedAt) < MAX_AGE_MS) return { ...cached, cached: true };
    }
    return run(url, dir, opts.onProgress ?? (() => {}));
  })().finally(() => inflight.delete(key));
  inflight.set(key, p);
  return p;
}

async function readManifest(dir: string): Promise<CaptureManifest | null> {
  try { return JSON.parse(await readFile(join(dir, 'manifest.json'), 'utf8')) as CaptureManifest; } catch { return null; }
}

type PageData = {
  url: string; title: string; lang?: string; description?: string; viewport: { width: number; height: number }; height: number;
  fixed: Array<{ tag: string; x: number; y: number; w: number; h: number }>;
  sections: Array<{ i: number; name: string; tag: string; id?: string; path: string; x: number; y: number; w: number; h: number; copy: Array<{ tag: string; text: string; href?: string }>; html: string }>;
  tokens: CaptureManifest['tokens']; fontFaces: Array<{ family: string; weight: string; style: string; urls: string[] }>;
  sheets: string[]; inlineCss: string[]; assets: Array<{ url: string; kind: string }>; layout: unknown; boxes: number; truncated: boolean;
};

async function run(url: string, dir: string, progress: CaptureProgress): Promise<CaptureManifest> {
  const t0 = Date.now();
  await rm(dir, { recursive: true, force: true });
  await mkdir(join(dir, 'sections'), { recursive: true });
  await mkdir(join(dir, 'assets'), { recursive: true });
  const ses = session.fromPartition(PARTITION);
  progress('loading');
  // Pictures and fonts download while the windows still take screenshots (each viewport adds its list when measured).
  const fetcher = new AssetFetcher(dir, ses, url);
  // Mobile measures the sections desktop found (same parts of the page), so section n is the same content in both.
  let shareSections!: (s: PageData['sections'] | null) => void;
  const desktopSections = new Promise<PageData['sections'] | null>((r) => { shareSections = r; });
  const desktopRun = captureViewport(url, 'desktop', dir, ses, progress, { share: shareSections, assets: (d) => fetcher.add(d) });
  desktopRun.catch(() => shareSections(null));
  const [desktop, mobile] = await Promise.all([desktopRun, captureViewport(url, 'mobile', dir, ses, progress, { follow: desktopSections, assets: (d) => fetcher.add(d) })]);
  progress('assets');
  const tAssets = Date.now();
  const [assets, css] = await Promise.all([fetcher.done(), fetchCss(desktop!.data, ses)]);
  await writeFile(join(dir, 'styles.css'), css);
  const files = (name: string, value: unknown) => writeFile(join(dir, name), typeof value === 'string' ? value : `${JSON.stringify(value, null, 1)}\n`);
  const fonts = desktop!.data.fontFaces.filter((f) => f.urls.length).map((f) => ({ family: f.family, weight: f.weight, style: f.style, files: f.urls.map((u) => assets.get(u)).filter((x): x is string => !!x) }));
  const copy = desktop!.data.sections.map((s) => ({ section: s.i, name: s.name, items: s.copy }));
  await Promise.all([
    files('tokens.json', desktop!.data.tokens),
    files('copy.json', copy),
    files('layout-desktop.json', desktop!.data.layout),
    files('layout-mobile.json', mobile!.data.layout),
    ...desktop!.data.sections.map((s) => writeFile(join(dir, 'sections', `desktop-${String(s.i + 1).padStart(2, '0')}.html`), s.html)),
  ]);
  const manifest: CaptureManifest = {
    url, finalUrl: desktop!.data.url, title: desktop!.data.title, description: desktop!.data.description, lang: desktop!.data.lang,
    capturedAt: new Date().toISOString(), ms: { desktop: desktop!.ms, mobile: mobile!.ms, assets: Date.now() - tAssets, total: Date.now() - t0 },
    viewports: { desktop: desktop!.view, mobile: mobile!.view },
    tokens: desktop!.data.tokens, fonts,
    assets: [...[...assets].map(([u, file]) => ({ url: u, file })), ...desktop!.shots, ...mobile!.shots],
    stylesheets: desktop!.data.sheets, truncated: desktop!.data.truncated || mobile!.data.truncated,
  };
  await files('manifest.json', manifest);
  return manifest;
}

async function captureViewport(url: string, name: CaptureViewportName, dir: string, ses: Session, progress: CaptureProgress, link: { share?: (s: PageData['sections']) => void; follow?: Promise<PageData['sections'] | null>; assets: (d: PageData) => void }) {
  const t0 = Date.now();
  const vp = CAPTURE_VIEWPORTS[name];
  const win = new BrowserWindow({ show: false, width: vp.width, height: vp.height, paintWhenInitiallyHidden: true, webPreferences: { session: ses, backgroundThrottling: false, sandbox: true, contextIsolation: true, javascript: true } });
  const wc = win.webContents;
  wc.setAudioMuted(true);
  wc.setWindowOpenHandler(() => ({ action: 'deny' }));
  try {
    await win.loadURL('about:blank');
    wc.debugger.attach('1.3');
    const cdp = <T>(method: string, params?: object) => wc.debugger.sendCommand(method, params) as Promise<T>;
    await cdp('Emulation.setDeviceMetricsOverride', { width: vp.width, height: vp.height, deviceScaleFactor: 1, mobile: vp.mobile });
    if (vp.mobile) await cdp('Emulation.setUserAgentOverride', { userAgent: MOBILE_UA });
    await withTimeout(win.loadURL(url), 30_000).catch((e: Error) => { if (!wc.getURL() || wc.getURL() === 'about:blank') throw new Error(`Could not open ${url}: ${e.message}`); });
    await wc.insertCSS(FREEZE_CSS);
    progress(`${name}: page loaded`);
    const height = Math.min(MAX_PAGE, Number(await evaluate(wc, SCROLL_THROUGH)) || vp.height);
    const data = await pageData(wc);
    link.assets(data);
    link.share?.(data.sections);
    const lead = link.follow ? await link.follow : null;
    if (lead?.length) {
      const mapped = (await evaluate(wc, `JSON.stringify(window.__archaSectionsAt(${JSON.stringify(lead.map((x) => ({ i: x.i, name: x.name, path: x.path })))}))`)) as string;
      const at = JSON.parse(mapped) as PageData['sections'];
      if (at.length >= lead.length * 0.6) data.sections = at;
    }
    await writeFile(join(dir, name === 'desktop' ? 'page.html' : 'page-mobile.html'), String(await evaluate(wc, 'document.documentElement.outerHTML')));
    progress(`${name}: screenshots`);
    const tiles = await screenshotTiles(cdp, wc, vp, height);
    progress(`${name}: files`);
    // The whole page as JPEG (big, only for looking and compare); sections stay PNG so text is crisp.
    const full = name === 'desktop' ? 'desktop-full.jpg' : 'mobile-full.jpg';
    // <canvas>, <iframe> and video have no markup to rebuild: their pixels become pictures the import places.
    const shots = await cropShots(data.layout, tiles, dir, name);
    const sections: CaptureSection[] = [];
    // Sections are cropped out of the tiles (one capture, consistent pixels); a section across tiles is cut at the seam.
    await Promise.all(tiles.map(async (t, ti) => writeFile(join(dir, tiles.length === 1 ? full : full.replace('.jpg', `-${ti + 1}.jpg`)), t.png.toJPEG(90))));
    await writeFile(join(dir, `${name}-preview.jpg`), preview(tiles, name === 'desktop' ? 400 : 200).toJPEG(72));
    for (const s of data.sections) {
      const file = `sections/${name}-${String(s.i + 1).padStart(2, '0')}-${slug(s.name)}.png`;
      const crop = cropRange(tiles, s.y, s.y + s.h);
      if (!crop) continue;
      await writeFile(join(dir, file), crop.toPNG());
      sections.push({ i: s.i, name: s.name, tag: s.tag, path: s.path, y: s.y, h: s.h, shot: file, copy: s.copy.length });
    }
    return {
      data, shots, ms: Date.now() - t0,
      view: { width: vp.width, height, full: tiles.length === 1 ? [full] : tiles.map((_, ti) => full.replace('.jpg', `-${ti + 1}.jpg`)), tileHeight: TILE, sections, background: data.tokens.background },
    };
  } finally {
    if (!win.isDestroyed()) win.destroy();
  }
}

/** The in-page result can be ~1 MB of JSON: it stays in the page and comes back in chunks (one big reply stalls). */
async function pageData(wc: WebContents): Promise<PageData> {
  const len = Number(await evaluate(wc, CAPTURE_PAGE));
  let json = '';
  for (let i = 0; i < len; i += 256 * 1024) json += String(await evaluate(wc, `window.__archaCapture.slice(${i}, ${i + 256 * 1024})`));
  await evaluate(wc, 'delete window.__archaCapture');
  return JSON.parse(json) as PageData;
}

async function evaluate(wc: WebContents, expression: string): Promise<unknown> {
  const r = await withTimeout(wc.debugger.sendCommand('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true }) as Promise<{ result: { value?: unknown }; exceptionDetails?: { exception?: { description?: string }; text?: string } }>, 45_000);
  if (r.exceptionDetails) throw new Error(`Page script failed: ${r.exceptionDetails.exception?.description ?? r.exceptionDetails.text}`);
  return r.result.value;
}

type Tile = { y: number; png: Electron.NativeImage };

async function screenshotTiles(cdp: <T>(m: string, p?: object) => Promise<T>, wc: WebContents, vp: { width: number; height: number; mobile: boolean }, height: number): Promise<Tile[]> {
  const tiles: Tile[] = [];
  for (let y = 0; y < height; y += TILE) {
    const h = Math.min(TILE, height - y);
    await cdp('Emulation.setDeviceMetricsOverride', { width: vp.width, height: h, deviceScaleFactor: 1, mobile: vp.mobile });
    await evaluate(wc, `window.scrollTo(0, ${y}); new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))`);
    await sleep(120);
    const { data } = await withTimeout(cdp<{ data: string }>('Page.captureScreenshot', { format: 'png', fromSurface: true, captureBeyondViewport: false, optimizeForSpeed: true }), 30_000);
    tiles.push({ y, png: nativeImage.createFromBuffer(Buffer.from(data, 'base64')) });
  }
  return tiles;
}

/** The whole page small (for a first look): every tile shrunk to `width` and stacked, at most 4000 px tall. */
function preview(tiles: Tile[], width: number): Electron.NativeImage {
  const parts = tiles.map((t) => {
    const s = t.png.getSize();
    return t.png.resize({ width, height: Math.max(1, Math.round((s.height * width) / s.width)), quality: 'good' });
  });
  const height = Math.min(4000, parts.reduce((n, p) => n + p.getSize().height, 0));
  const out = Buffer.alloc(width * height * 4);
  let y = 0;
  for (const p of parts) {
    const bmp = p.toBitmap();
    const rows = Math.min(p.getSize().height, height - y);
    if (rows <= 0) break;
    bmp.copy(out, y * width * 4, 0, rows * width * 4);
    y += rows;
  }
  return nativeImage.createFromBitmap(out, { width, height });
}

type ShotBox = { k: string; x: number; y: number; w: number; h: number; src?: string; children?: ShotBox[] };

/** Pixels of every `shot` box (canvas, iframe) cut out of the tiles into assets/; the box gets a capture:// src. */
async function cropShots(layout: unknown, tiles: Tile[], dir: string, vp: string): Promise<Array<{ url: string; file: string }>> {
  const out: Array<{ url: string; file: string }> = [];
  const walk = async (n: ShotBox) => {
    if (n.k === 'shot' && n.w >= 4 && n.h >= 4 && out.length < 40) {
      const t = tiles.find((x) => n.y >= x.y && n.y < x.y + x.png.getSize().height);
      if (t) {
        const size = t.png.getSize();
        const x = Math.max(0, Math.round(n.x)), y = Math.max(0, Math.round(n.y - t.y));
        const w = Math.min(Math.round(n.w), size.width - x), h = Math.min(Math.round(n.h), size.height - y);
        if (w > 0 && h > 0) {
          const file = `assets/shot-${vp}-${out.length + 1}.png`;
          await writeFile(join(dir, file), t.png.crop({ x, y, width: w, height: h }).toPNG());
          n.src = `capture://shot/${vp}/${out.length + 1}`;
          out.push({ url: n.src, file });
        }
      }
    }
    for (const c of n.children ?? []) await walk(c);
  };
  await walk(layout as ShotBox);
  return out;
}

/** Page rows [y0, y1) out of the tiles (the first tile holding y0; cut at its end). */
function cropRange(tiles: Tile[], y0: number, y1: number): Electron.NativeImage | null {
  const t = tiles.find((x) => y0 >= x.y && y0 < x.y + x.png.getSize().height) ?? tiles.at(-1);
  if (!t) return null;
  const size = t.png.getSize();
  const y = Math.max(0, Math.min(size.height - 1, y0 - t.y));
  const h = Math.max(1, Math.min(y1 - y0, size.height - y));
  return t.png.crop({ x: 0, y, width: size.width, height: h });
}

const EXT: Record<string, string> = { 'image/png': '.png', 'image/jpeg': '.jpg', 'image/webp': '.webp', 'image/gif': '.gif', 'image/svg+xml': '.svg', 'image/avif': '.avif', 'font/woff2': '.woff2', 'font/woff': '.woff', 'font/ttf': '.ttf', 'font/otf': '.otf', 'image/x-icon': '.ico', 'image/vnd.microsoft.icon': '.ico' };

/** Every picture and font file the viewports used, 8 at a time, into assets/; url → path relative to the capture. */
class AssetFetcher {
  private seen = new Set<string>();
  private queue: Array<[string, string]> = [];
  private out = new Map<string, string>();
  private total = 0;
  private workers: Array<Promise<void>> = [];
  private running = 0;

  constructor(private readonly dir: string, private readonly ses: Session, private readonly referer: string) {}

  add(d: PageData) {
    for (const x of d.assets) if (!this.seen.has(x.url) && /^https?:/.test(x.url)) { this.seen.add(x.url); this.queue.push([x.url, x.kind]); }
    while (this.running < 8 && this.queue.length) { this.running++; this.workers.push(this.work().finally(() => { this.running--; })); }
  }

  async done(): Promise<Map<string, string>> {
    while (this.workers.length) await Promise.all(this.workers.splice(0));
    return this.out;
  }

  private async work() {
    const { dir, ses } = this;
    for (let job = this.queue.shift(); job; job = this.queue.shift()) {
      const [url, kind] = job;
      try {
        const res = await withTimeout(ses.fetch(url, { headers: { Referer: this.referer } }), 20_000);
        if (!res.ok) continue;
        const buf = Buffer.from(await res.arrayBuffer());
        if (buf.length > ASSET_LIMIT || this.total + buf.length > ASSET_TOTAL) continue;
        this.total += buf.length;
        const type = (res.headers.get('content-type') ?? '').split(';')[0]!.trim();
        const ext = EXT[type] ?? (extname(new URL(url).pathname).toLowerCase().slice(0, 6) || (kind === 'font' ? '.woff2' : '.bin'));
        const file = `assets/${kind === 'font' ? 'fonts/' : ''}${createHash('sha1').update(url).digest('hex').slice(0, 12)}${ext}`;
        await mkdir(join(dir, 'assets', 'fonts'), { recursive: true });
        await writeFile(join(dir, file), buf);
        this.out.set(url, file);
      } catch { /* one missing picture does not fail the capture */ }
    }
  }
}

async function fetchCss(d: PageData, ses: Session): Promise<string> {
  const parts = await Promise.all(d.sheets.map(async (href) => {
    try { const r = await withTimeout(ses.fetch(href), 15_000); return r.ok ? `/* ${href} */\n${await r.text()}` : `/* ${href}: ${r.status} */`; } catch (e) { return `/* ${href}: ${(e as Error).message} */`; }
  }));
  return [...parts, ...d.inlineCss.map((c, i) => `/* inline <style> ${i + 1} */\n${c}`)].join('\n\n');
}

function withTimeout<T>(p: Promise<T>, ms: number): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const t = setTimeout(() => reject(new Error(`timed out after ${Math.round(ms / 1000)} s`)), ms);
    p.then((v) => { clearTimeout(t); resolve(v); }, (e) => { clearTimeout(t); reject(e); });
  });
}

