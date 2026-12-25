import { applyOps, ArchaDocument, insertOpsFor } from '@archa/core';
import type { NodeInput } from '@archa/schema';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { FrameBitmapCache } from './cache';
import { drawNode } from './draw';
import { setDrawQuality } from './quality';

function recordingCtx() {
  const filters: string[] = [];
  const shadowBlurs: number[] = [];
  const ctx = {
    setTransform: () => {},
    clearRect: () => {},
    scale: () => {},
    translate: () => {},
    rotate: () => {},
    save: () => {},
    restore: () => {},
    beginPath: () => {},
    rect: () => {},
    roundRect: () => {},
    fill: () => {},
    stroke: () => {},
    clip: () => {},
    drawImage: () => {},
    getTransform: () => ({ a: 1, b: 0 }),
    canvas: {},
    fillStyle: '',
    strokeStyle: '',
    globalAlpha: 1,
    lineWidth: 1,
    shadowColor: '',
    shadowOffsetX: 0,
    shadowOffsetY: 0,
    set filter(v: string) {
      filters.push(v);
    },
    get filter() {
      return filters.at(-1) ?? 'none';
    },
    set shadowBlur(v: number) {
      shadowBlurs.push(v);
    },
    get shadowBlur() {
      return shadowBlurs.at(-1) ?? 0;
    },
  };
  return { ctx: ctx as unknown as CanvasRenderingContext2D, filters, shadowBlurs };
}

class StubOffscreenCanvas {
  width: number;
  height: number;
  constructor(w: number, h: number) {
    this.width = w;
    this.height = h;
  }
  getContext() {
    return recordingCtx().ctx;
  }
}

describe('draw quality and cache coherence', () => {
  beforeEach(() => {
    vi.stubGlobal('OffscreenCanvas', StubOffscreenCanvas);
    setDrawQuality('full');
  });

  afterEach(() => {
    setDrawQuality('full');
    vi.unstubAllGlobals();
  });

  it('skips blur and shadowBlur during interactive gestures and restores them at full quality', () => {
    const doc = ArchaDocument.create('Quality');
    const root = doc.pages[0]!.rootId;
    const { ops, rootId } = insertOpsFor(
      {
        type: 'rect',
        name: 'Card',
        x: 0,
        y: 0,
        width: 200,
        height: 100,
        fills: ['#ffffff'],
        effects: [
          { type: 'drop-shadow', color: '#00000066', x: 0, y: 12, blur: 24 },
          { type: 'layer-blur', radius: 16 },
          { type: 'background-blur', radius: 12 },
        ],
      } as unknown as NodeInput,
      root,
    );
    applyOps(doc, ops);
    const node = doc.require(rootId);

    setDrawQuality('interactive');
    const fast = recordingCtx();
    drawNode(fast.ctx, doc, node);
    expect(fast.filters).toHaveLength(0);
    expect(fast.shadowBlurs).toHaveLength(0);

    setDrawQuality('full');
    const full = recordingCtx();
    drawNode(full.ctx, doc, node);
    expect(full.filters.length).toBeGreaterThan(0);
    expect(full.shadowBlurs.length).toBeGreaterThan(0);
  });

  it('keeps full bitmaps warm during interactive mode and re-bakes interactive bitmaps once back at full quality', () => {
    const doc = ArchaDocument.create('Coherence');
    const root = doc.pages[0]!.rootId;
    const { ops: o1, rootId: f1 } = insertOpsFor({ type: 'frame', name: 'Slide 1', width: 100, height: 100, fills: ['#fff'] } as unknown as NodeInput, root);
    const { ops: o2, rootId: f2 } = insertOpsFor({ type: 'frame', name: 'Slide 2', width: 100, height: 100, fills: ['#fff'] } as unknown as NodeInput, root);
    applyOps(doc, [...o1, ...o2]);
    const cache = new FrameBitmapCache(10 * 1024 * 1024);

    // Slide 1 baked at full quality.
    setDrawQuality('full');
    cache.get(doc, f1, 1);
    expect(cache.stats().misses).toBe(1);

    // During gesture: Slide 1 stays a HIT, Slide 2 bakes at interactive quality.
    setDrawQuality('interactive');
    cache.get(doc, f1, 1);
    cache.get(doc, f2, 1);
    expect(cache.stats().hits).toBe(1);
    expect(cache.stats().misses).toBe(2);

    // Returning to full quality: Slide 1 stays a HIT, Slide 2 re-bakes at full quality.
    setDrawQuality('full');
    cache.get(doc, f1, 1);
    cache.get(doc, f2, 1);
    expect(cache.stats().hits).toBe(2);
    expect(cache.stats().misses).toBe(3);
  });
});
