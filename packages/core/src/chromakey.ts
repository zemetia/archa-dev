/*
 * Chroma key (blueprint RENDERING/07): turns the flat colour behind a subject (a "greenscreen") into
 * transparency. Pure pixel maths on RGBA bytes — no DOM, no canvas — so the app, tests and any host
 * run the same code. Distance is measured on the chroma plane (Cb/Cr), so shaded or noisy backgrounds
 * of the same hue still key out; edges are soft, thin fringes are pulled in, and the key colour that
 * bled onto the subject is removed (despill).
 */

export type Rgb = { r: number; g: number; b: number };

export type KeyOptions = {
  /** `#rrggbb`, `green` | `magenta` | `blue` | `auto` (sample the picture's border). Default auto. */
  color?: string;
  /** 0–100: how far from the key colour still counts as background. Default 40. */
  tolerance?: number;
  /** Pixels of edge softening / fringe removal, 0–8. Default 1. */
  feather?: number;
  /** Remove the key colour from the subject's edges. Default true. */
  despill?: boolean;
};

export type KeyStats = {
  /** Share of all pixels that ended up fully or mostly transparent. */
  transparent: number;
  /** Share of the border pixels still visible (should be ~0 for a clean key). */
  borderOpaque: number;
  /** How much of the border was the key colour before keying (1 = a flat backdrop). */
  borderMatch: number;
};

export type KeyResult = { key: Rgb; hex: string; stats: KeyStats; issues: string[]; ok: boolean };

export const KEY_COLORS: Record<string, Rgb> = {
  green: { r: 0, g: 255, b: 0 },
  magenta: { r: 255, g: 0, b: 255 },
  blue: { r: 0, g: 0, b: 255 },
};

export const toHex = ({ r, g, b }: Rgb) => `#${[r, g, b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`;

/** `#rgb` / `#rrggbb` / a name from KEY_COLORS → Rgb; null for `auto` or anything unreadable. */
export function parseKeyColor(c: string | undefined): Rgb | null {
  const s = (c ?? '').trim().toLowerCase();
  if (KEY_COLORS[s]) return KEY_COLORS[s]!;
  const m = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/.exec(s);
  if (!m) return null;
  const h = m[1]!.length === 3 ? m[1]!.replace(/./g, (x) => x + x) : m[1]!;
  return { r: parseInt(h.slice(0, 2), 16), g: parseInt(h.slice(2, 4), 16), b: parseInt(h.slice(4, 6), 16) };
}

const cb = (r: number, g: number, b: number) => -0.168736 * r - 0.331264 * g + 0.5 * b;
const cr = (r: number, g: number, b: number) => 0.5 * r - 0.418688 * g - 0.081312 * b;

/** Indexes (pixel numbers) of the outer ring, about 2% of the shorter side wide (at least 1 px). */
function ringPixels(w: number, h: number): number[] {
  const t = Math.max(1, Math.round(Math.min(w, h) * 0.02));
  const out: number[] = [];
  for (let y = 0; y < h; y++) {
    const edgeRow = y < t || y >= h - t;
    for (let x = 0; x < w; x++) if (edgeRow || x < t || x >= w - t) out.push(y * w + x);
  }
  return out;
}

/**
 * The colour of the backdrop: the most common colour on the picture's border. `match` is the share of
 * the border that colour covers — low means the border is not a flat backdrop (a photo, a gradient).
 */
export function detectKey(rgba: ArrayLike<number>, w: number, h: number): { key: Rgb; match: number } {
  const ring = ringPixels(w, h);
  const buckets = new Map<number, { n: number; r: number; g: number; b: number }>();
  for (const p of ring) {
    const i = p * 4;
    if (rgba[i + 3]! < 128) continue;
    const k = ((rgba[i]! >> 5) << 6) | ((rgba[i + 1]! >> 5) << 3) | (rgba[i + 2]! >> 5);
    const e = buckets.get(k) ?? { n: 0, r: 0, g: 0, b: 0 };
    e.n++; e.r += rgba[i]!; e.g += rgba[i + 1]!; e.b += rgba[i + 2]!;
    buckets.set(k, e);
  }
  let best: { n: number; r: number; g: number; b: number } | undefined;
  for (const e of buckets.values()) if (!best || e.n > best.n) best = e;
  if (!best) return { key: KEY_COLORS.green!, match: 0 };
  const key = { r: best.r / best.n, g: best.g / best.n, b: best.b / best.n };
  return { key, match: matchShare(rgba, ring, key) };
}

const chromaScale = (k: Rgb) => Math.max(60, Math.hypot(cb(k.r, k.g, k.b), cr(k.r, k.g, k.b)));

function matchShare(rgba: ArrayLike<number>, pixels: number[], key: Rgb): number {
  const kb = cb(key.r, key.g, key.b), kr = cr(key.r, key.g, key.b), limit = chromaScale(key) * 0.5;
  let n = 0;
  for (const p of pixels) {
    const i = p * 4;
    if (Math.hypot(cb(rgba[i]!, rgba[i + 1]!, rgba[i + 2]!) - kb, cr(rgba[i]!, rgba[i + 1]!, rgba[i + 2]!) - kr) <= limit) n++;
  }
  return pixels.length ? n / pixels.length : 0;
}

/** Box blur of one alpha plane (radius r, edges clamped). */
function blurAlpha(a: Uint8ClampedArray | Float32Array, w: number, h: number, r: number): Float32Array {
  const tmp = new Float32Array(w * h), out = new Float32Array(w * h), d = 2 * r + 1;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      let s = 0;
      for (let k = -r; k <= r; k++) s += a[y * w + Math.min(w - 1, Math.max(0, x + k))]!;
      tmp[y * w + x] = s / d;
    }
  }
  for (let x = 0; x < w; x++) {
    for (let y = 0; y < h; y++) {
      let s = 0;
      for (let k = -r; k <= r; k++) s += tmp[Math.min(h - 1, Math.max(0, y + k)) * w + x]!;
      out[y * w + x] = s / d;
    }
  }
  return out;
}

/**
 * Keys the picture in place: alpha becomes 0 on the backdrop, soft on edges, 255 on the subject.
 * `ok` is false (and the pixels are left untouched) when the key colour is not there to remove.
 */
export function chromaKey(rgba: Uint8ClampedArray | Uint8Array, w: number, h: number, opts: KeyOptions = {}): KeyResult {
  const issues: string[] = [];
  const requested = parseKeyColor(opts.color);
  const ring = ringPixels(w, h);
  let key: Rgb;
  let borderMatch: number;
  if (requested) {
    // The model never paints exactly #00ff00: refine to the real backdrop when it is near the request.
    const det = detectKey(rgba, w, h);
    const near = Math.hypot(cb(det.key.r, det.key.g, det.key.b) - cb(requested.r, requested.g, requested.b), cr(det.key.r, det.key.g, det.key.b) - cr(requested.r, requested.g, requested.b)) <= chromaScale(requested) * 0.6;
    key = near && det.match > 0.5 ? det.key : requested;
    borderMatch = matchShare(rgba, ring, key);
  } else {
    const det = detectKey(rgba, w, h);
    key = det.key;
    borderMatch = det.match;
  }
  const hex = toHex(key);
  const flat = { key, hex, issues, ok: false };
  if (borderMatch < 0.5) {
    issues.push(`The picture's edge is not a flat ${requested ? hex : 'colour'} (${Math.round(borderMatch * 100)}% matches). Regenerate on a plain backdrop or use Remove background (on-device model).`);
    return { ...flat, stats: { transparent: 0, borderOpaque: 1, borderMatch } };
  }

  const tol = Math.min(100, Math.max(1, opts.tolerance ?? 40));
  const t1 = chromaScale(key) * (tol / 100) * 1.2;
  const t0 = t1 * 0.6;
  const kb = cb(key.r, key.g, key.b), kr = cr(key.r, key.g, key.b);
  const n = w * h;
  const alpha = new Float32Array(n);
  for (let p = 0; p < n; p++) {
    const i = p * 4;
    const d = Math.hypot(cb(rgba[i]!, rgba[i + 1]!, rgba[i + 2]!) - kb, cr(rgba[i]!, rgba[i + 1]!, rgba[i + 2]!) - kr);
    const a = d <= t0 ? 0 : d >= t1 ? 1 : (d - t0) / (t1 - t0);
    alpha[p] = a * (rgba[i + 3]! / 255) * 255;
  }

  // Feather: the edge is the smaller of the sharp and the blurred matte, so the fringe pixels that still
  // carry some backdrop are pulled inwards instead of leaving a halo.
  const feather = Math.min(8, Math.max(0, Math.round(opts.feather ?? 1)));
  const matte = feather > 0 ? blurAlpha(alpha, w, h, feather) : alpha;
  const near = (opts.despill ?? true) ? blurAlpha(alpha, w, h, 3) : null;

  // Unit key direction on the chroma plane, for despill.
  const kl = Math.hypot(kb, kr) || 1;
  const ux = kb / kl, uy = kr / kl;
  let clear = 0, borderOpaque = 0;
  const border = new Set(ring);
  for (let p = 0; p < n; p++) {
    const i = p * 4;
    const a = feather > 0 ? Math.min(alpha[p]!, matte[p]!) : alpha[p]!;
    if (near && a > 0 && near[p]! < 252) {
      // Remove the component of the pixel's chroma that points at the key colour, keep its brightness.
      const r = rgba[i]!, g = rgba[i + 1]!, b = rgba[i + 2]!;
      const y = 0.299 * r + 0.587 * g + 0.114 * b;
      let pb = cb(r, g, b), pr = cr(r, g, b);
      const spill = Math.max(0, pb * ux + pr * uy);
      const ref = kl * 0.1; // neutral stays; only the key-ward excess goes
      const cut = Math.max(0, spill - ref);
      pb -= cut * ux; pr -= cut * uy;
      rgba[i] = clamp(y + 1.402 * pr);
      rgba[i + 1] = clamp(y - 0.344136 * pb - 0.714136 * pr);
      rgba[i + 2] = clamp(y + 1.772 * pb);
    }
    rgba[i + 3] = Math.round(a);
    if (a < 128) clear++;
    if (a > 16 && border.has(p)) borderOpaque++;
  }
  const stats = { transparent: clear / n, borderOpaque: ring.length ? borderOpaque / ring.length : 0, borderMatch };
  if (stats.transparent < 0.02) issues.push(`Almost nothing matched ${hex}. The key colour may be wrong; try another or use Remove background.`);
  else if (stats.transparent > 0.97) issues.push(`Nearly everything was keyed out (${Math.round(stats.transparent * 100)}%). The subject may share the key colour; lower the tolerance or regenerate on another colour.`);
  if (stats.borderOpaque > 0.05) issues.push(`${Math.round(stats.borderOpaque * 100)}% of the edge is still visible: the backdrop is uneven. Raise the tolerance or use Remove background.`);
  return { ...flat, stats, ok: issues.length === 0 };
}

const clamp = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
