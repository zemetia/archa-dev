import { describe, expect, it } from 'vitest';
import { chromaKey, detectKey, parseKeyColor, type Rgb } from '../src/chromakey';

/* Synthetic "generated" pictures: a flat backdrop with noise, a disc subject with an antialiased edge that
 * has some backdrop mixed in (what a model really paints), and optionally spill on the subject. */

const W = 64, H = 64;

function rng(seed: number) { let s = seed; return () => ((s = (s * 1664525 + 1013904223) >>> 0) / 4294967296); }

function scene(bg: Rgb, subject: Rgb, opts: { noise?: number; spill?: number; radius?: number } = {}) {
  const rand = rng(7), noise = opts.noise ?? 6, rad = opts.radius ?? 18;
  const px = new Uint8ClampedArray(W * H * 4);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const d = Math.hypot(x - W / 2 + 0.5, y - H / 2 + 0.5);
      const cover = Math.max(0, Math.min(1, rad + 0.5 - d)); // 1 inside, soft 1-px edge
      const shade = 1 - 0.25 * (y / H); // the backdrop is lit unevenly
      const i = (y * W + x) * 4;
      const j = () => (rand() - 0.5) * 2 * noise;
      const spill = d < rad + 1 ? (opts.spill ?? 0) * Math.max(0, d - (rad - 3)) / 4 : 0;
      const sub = { r: subject.r, g: Math.min(255, subject.g + spill * 60), b: subject.b };
      px[i] = bg.r * shade * (1 - cover) + sub.r * cover + j();
      px[i + 1] = bg.g * shade * (1 - cover) + sub.g * cover + j();
      px[i + 2] = bg.b * shade * (1 - cover) + sub.b * cover + j();
      px[i + 3] = 255;
    }
  }
  return px;
}

const at = (px: Uint8ClampedArray, x: number, y: number) => { const i = (y * W + x) * 4; return { r: px[i]!, g: px[i + 1]!, b: px[i + 2]!, a: px[i + 3]! }; };
const GREEN = { r: 0, g: 255, b: 0 }, MAGENTA = { r: 255, g: 0, b: 255 }, BLUE = { r: 0, g: 0, b: 255 };
const RED = { r: 200, g: 40, b: 40 }, YELLOWGREEN = { r: 120, g: 190, b: 40 };

describe('parseKeyColor', () => {
  it('reads names, #rgb and #rrggbb; auto is null', () => {
    expect(parseKeyColor('green')).toEqual(GREEN);
    expect(parseKeyColor('#f0f')).toEqual(MAGENTA);
    expect(parseKeyColor('#0000FF')).toEqual(BLUE);
    expect(parseKeyColor('auto')).toBeNull();
    expect(parseKeyColor(undefined)).toBeNull();
  });
});

describe('detectKey', () => {
  it('finds a noisy green, magenta and blue backdrop', () => {
    for (const bg of [GREEN, MAGENTA, BLUE]) {
      const d = detectKey(scene(bg, RED), W, H);
      expect(d.match).toBeGreaterThan(0.9);
      expect(Math.abs(d.key.g - bg.g * 0.88)).toBeLessThan(40);
    }
  });
  it('reports a low match for a busy border', () => {
    const rand = rng(3), px = new Uint8ClampedArray(W * H * 4);
    for (let i = 0; i < px.length; i++) px[i] = i % 4 === 3 ? 255 : rand() * 255;
    expect(detectKey(px, W, H).match).toBeLessThan(0.5);
  });
});

describe('chromaKey', () => {
  it('clears a noisy green backdrop and keeps the subject (auto colour)', () => {
    const px = scene(GREEN, RED);
    const r = chromaKey(px, W, H);
    expect(r.ok).toBe(true);
    expect(at(px, 2, 2).a).toBe(0);
    expect(at(px, 60, 60).a).toBe(0);
    expect(at(px, 32, 32).a).toBe(255);
    expect(at(px, 32, 32).r).toBeGreaterThan(190);
    expect(r.stats.transparent).toBeGreaterThan(0.6);
    expect(r.stats.borderOpaque).toBe(0);
  });

  it('works for magenta and blue backdrops', () => {
    for (const bg of [MAGENTA, BLUE]) {
      const px = scene(bg, YELLOWGREEN);
      const r = chromaKey(px, W, H, { color: bg === MAGENTA ? 'magenta' : 'blue' });
      expect(r.ok).toBe(true);
      expect(at(px, 1, 1).a).toBe(0);
      expect(at(px, 32, 32).a).toBe(255);
    }
  });

  it('keeps a green subject when the backdrop is magenta, and removes nothing green', () => {
    const px = scene(MAGENTA, { r: 30, g: 170, b: 60 });
    chromaKey(px, W, H, { color: 'magenta' });
    const c = at(px, 32, 32);
    expect(c.a).toBe(255);
    expect(c.g).toBeGreaterThan(140);
  });

  it('is soft on the edge and despills the backdrop colour out of it', () => {
    const px = scene(GREEN, RED);
    chromaKey(px, W, H, { feather: 1, despill: true });
    let soft = 0, greenish = 0;
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const p = at(px, x, y);
      if (p.a > 10 && p.a < 245) soft++;
      if (p.a > 60 && p.g > Math.max(p.r, p.b) + 25) greenish++;
    }
    expect(soft).toBeGreaterThan(20);
    expect(greenish).toBe(0);
  });

  it('without despill the edge keeps its green tint (so despill does something)', () => {
    const on = scene(GREEN, RED), off = scene(GREEN, RED);
    chromaKey(on, W, H, { despill: true });
    chromaKey(off, W, H, { despill: false });
    const sum = (p: Uint8ClampedArray) => { let g = 0; for (let i = 0; i < p.length; i += 4) if (p[i + 3]! > 0) g += Math.max(0, p[i + 1]! - p[i]!); return g; };
    expect(sum(on)).toBeLessThan(sum(off));
  });

  it('a feather of 0 gives a hard matte', () => {
    const px = scene(GREEN, RED, { noise: 0 });
    chromaKey(px, W, H, { feather: 0 });
    expect(at(px, 32, 32).a).toBe(255);
    expect(at(px, 0, 0).a).toBe(0);
  });

  it('leaves the picture untouched and says why when the edge is not a flat backdrop', () => {
    const rand = rng(11), px = new Uint8ClampedArray(W * H * 4);
    for (let i = 0; i < px.length; i++) px[i] = i % 4 === 3 ? 255 : rand() * 255;
    const before = px.slice();
    const r = chromaKey(px, W, H);
    expect(r.ok).toBe(false);
    expect(r.issues[0]).toMatch(/Remove background/);
    expect(Array.from(px)).toEqual(Array.from(before));
  });

  it('flags a requested colour that is not in the picture', () => {
    const px = scene(MAGENTA, RED);
    const before = px.slice();
    const r = chromaKey(px, W, H, { color: 'green' });
    expect(r.ok).toBe(false);
    expect(Array.from(px)).toEqual(Array.from(before));
  });

  it('flags a subject that shares the key colour (everything keyed)', () => {
    const px = scene(GREEN, { r: 0, g: 250, b: 0 }, { radius: 40 });
    const r = chromaKey(px, W, H);
    expect(r.ok).toBe(false);
    expect(r.issues.join(' ')).toMatch(/Nearly everything|subject/);
  });

  it('tolerance widens what counts as backdrop', () => {
    const lo = scene(GREEN, RED, { noise: 40 }), hi = scene(GREEN, RED, { noise: 40 });
    chromaKey(lo, W, H, { tolerance: 8, feather: 0 });
    chromaKey(hi, W, H, { tolerance: 60, feather: 0 });
    const count = (p: Uint8ClampedArray) => { let n = 0; for (let i = 3; i < p.length; i += 4) if (p[i] === 0) n++; return n; };
    expect(count(hi)).toBeGreaterThanOrEqual(count(lo));
  });
});
