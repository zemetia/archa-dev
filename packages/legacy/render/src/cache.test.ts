import { applyOps, ArchaDocument, insertOpsFor } from '@archa/core';
import type { NodeInput } from '@archa/schema';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { FrameBitmapCache } from './cache';

class StubOffscreenCanvas {
  width: number;
  height: number;
  constructor(w: number, h: number) {
    this.width = w;
    this.height = h;
  }
  getContext() {
    return {
      setTransform: () => {},
      clearRect: () => {},
      scale: () => {},
      translate: () => {},
      save: () => {},
      restore: () => {},
      beginPath: () => {},
      rect: () => {},
      roundRect: () => {},
      fill: () => {},
      stroke: () => {},
      clip: () => {},
      getTransform: () => ({ a: 1, b: 0 }),
      fillStyle: '',
      strokeStyle: '',
      globalAlpha: 1,
      lineWidth: 1,
      filter: 'none',
    };
  }
}

function makeDoc(count: number, w = 100, h = 100) {
  const doc = ArchaDocument.create('Cache test');
  const root = doc.pages[0]!.rootId;
  const ids: string[] = [];
  for (let i = 0; i < count; i++) {
    const { ops, rootId } = insertOpsFor({ type: 'frame', name: `F${i}`, x: i * 120, y: 0, width: w, height: h, fills: ['#fff'] } as unknown as NodeInput, root);
    applyOps(doc, ops);
    ids.push(rootId);
  }
  doc.revision = 1;
  return { doc, ids };
}

describe('FrameBitmapCache', () => {
  beforeEach(() => {
    vi.stubGlobal('OffscreenCanvas', StubOffscreenCanvas);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('evicts least-recently-used entries in Map insertion order and tracks stats', () => {
    // Each 100x100 frame at bucket=1 is 102*102*4 = 41616 bytes.
    const perFrame = 102 * 102 * 4;
    const cache = new FrameBitmapCache(perFrame * 3 + 10);
    const { doc, ids } = makeDoc(4, 100, 100);
    const [a, b, c, d] = ids as [string, string, string, string];

    cache.get(doc, a, 1);
    cache.get(doc, b, 1);
    cache.get(doc, c, 1);
    // Touch A so B becomes the least recently used.
    cache.get(doc, a, 1);
    expect(cache.stats().hits).toBe(1);
    expect(cache.stats().misses).toBe(3);

    // Adding D exceeds budget (4 > 3), evicts down to <= 80% (2.4 -> 2 entries): B and C go, A and D stay.
    cache.get(doc, d, 1);
    const st = cache.stats();
    expect(st.evictions).toBe(2);
    expect(st.entries).toBe(2);

    // A must still be a hit; B must be a miss.
    cache.get(doc, a, 1);
    expect(cache.stats().hits).toBe(2);
    cache.get(doc, b, 1);
    expect(cache.stats().misses).toBe(5);
  });

  it('skips caching a single entry larger than half the budget', () => {
    const cache = new FrameBitmapCache(10000);
    const { doc, ids } = makeDoc(1, 100, 100);
    expect(cache.get(doc, ids[0]!, 1)).toBeNull();
    expect(cache.stats().entries).toBe(0);
    expect(cache.stats().evictions).toBe(0);
  });

  it('adapts budget for HiDPI viewport within safe bounds', () => {
    const cache = new FrameBitmapCache();
    cache.adaptBudget({ width: 1920, height: 1080 }, 2);
    expect(cache.budget).toBeGreaterThanOrEqual(256 * 1024 * 1024);
    expect(cache.budget).toBeLessThanOrEqual(512 * 1024 * 1024);
  });

  describe('interactive gestures (zoom/pan)', () => {
    it('reuses a bitmap of the same content at another bucket instead of re-baking', () => {
      const cache = new FrameBitmapCache();
      const { doc, ids } = makeDoc(1, 100, 100);
      const first = cache.get(doc, ids[0]!, 1)!;
      expect(cache.stats().misses).toBe(1);
      const during = cache.get(doc, ids[0]!, 4, 'interactive');
      expect(during).toBe(first);
      expect(cache.bucketOf(during!)).toBe(1);
      expect(cache.stats().misses).toBe(1);
      expect(cache.stats().hits).toBe(1);
    });

    it('bakes a gesture miss at half scale, then re-bakes at the exact bucket and full quality afterwards', () => {
      const cache = new FrameBitmapCache();
      const { doc, ids } = makeDoc(1, 100, 100);
      const coarse = cache.get(doc, ids[0]!, 2, 'interactive')!;
      expect(coarse.width).toBe(102);
      expect(cache.bucketOf(coarse)).toBe(1);
      const full = cache.get(doc, ids[0]!, 2, 'full')!;
      expect(cache.stats().misses).toBe(2);
      expect(full.width).toBe(202);
      expect(cache.bucketOf(full)).toBe(2);
      // settled: the exact bucket now hits, and a different bucket at full quality does not reuse it
      expect(cache.get(doc, ids[0]!, 2, 'full')).toBe(full);
      cache.get(doc, ids[0]!, 1, 'full');
      expect(cache.stats().misses).toBe(3);
    });

    it('never shows a stale bitmap after an edit, gesture or not', () => {
      const cache = new FrameBitmapCache();
      const { doc, ids } = makeDoc(1, 100, 100);
      const before = cache.get(doc, ids[0]!, 1)!;
      doc.require(ids[0]!).width = 150;
      doc.revision += 1;
      const during = cache.get(doc, ids[0]!, 1, 'interactive')!;
      expect(during).not.toBe(before);
      expect(cache.stats().misses).toBe(2);
      // a no-revision edit (drag preview) is covered by invalidate(), as in Canvas
      (doc.require(ids[0]!) as unknown as { fills: string[] }).fills = ['#000'];
      cache.invalidate([ids[0]!], doc);
      cache.get(doc, ids[0]!, 1, 'interactive');
      expect(cache.stats().misses).toBe(3); // re-baked (the canvas object may be recycled, the content is not)
    });
  });
});
