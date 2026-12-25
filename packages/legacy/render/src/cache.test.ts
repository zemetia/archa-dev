import { applyOps, ArchaDocument, insertOpsFor } from '@archa/core';
import type { NodeInput } from '@archa/schema';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { adaptiveZoomBucket, FrameBitmapCache } from './cache';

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

  it('lowers zoom bucket for thumbnails and non-visible frames', () => {
    expect(adaptiveZoomBucket(1, 2)).toBe(2);
    expect(adaptiveZoomBucket(1, 2, { thumbnail: true })).toBe(0.5);
    expect(adaptiveZoomBucket(1, 2, { visible: false })).toBe(0.25);
  });
});
