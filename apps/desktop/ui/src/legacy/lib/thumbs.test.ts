import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  clearThumbCache,
  getCachedThumb,
  getThumbCacheStats,
  releaseThumbUrl,
  retainThumbUrl,
  scheduleRender,
  setCachedThumb,
} from './thumbs';

describe('thumbs byte LRU, deferred ObjectURL revoke, and priority queue', () => {
  const revoked: string[] = [];

  beforeEach(() => {
    revoked.length = 0;
    vi.stubGlobal('URL', {
      ...URL,
      revokeObjectURL: vi.fn((url: string) => {
        revoked.push(url);
      }),
    });
    clearThumbCache();
  });

  afterEach(() => {
    clearThumbCache();
    vi.unstubAllGlobals();
  });

  it('evicts oldest entries by byte budget and revokes unreferenced ObjectURLs immediately', () => {
    setCachedThumb('k1', 'blob:1', 60, 100, 10);
    setCachedThumb('k2', 'blob:2', 50, 100, 10);
    // Total would be 110 > 100, so k1 is evicted and revoked immediately.
    expect(getCachedThumb('k1')).toBeNull();
    expect(getCachedThumb('k2')).toBe('blob:2');
    expect(revoked).toEqual(['blob:1']);
    expect(getThumbCacheStats().bytes).toBe(50);
  });

  it('defers revoking an evicted ObjectURL while an <img> still retains it', () => {
    setCachedThumb('k1', 'blob:1', 60, 100, 10);
    retainThumbUrl('blob:1');
    setCachedThumb('k2', 'blob:2', 60, 100, 10);

    // Evicted from cache, but NOT revoked yet because refCount is 1.
    expect(getCachedThumb('k1')).toBeNull();
    expect(revoked).toEqual([]);
    expect(getThumbCacheStats().pendingRevokes).toBe(1);

    // Once released, revokeObjectURL fires immediately.
    releaseThumbUrl('blob:1');
    expect(revoked).toEqual(['blob:1']);
    expect(getThumbCacheStats().pendingRevokes).toBe(0);
  });

  it('runs higher-priority queued jobs first and respects cancellation', async () => {
    const order: string[] = [];
    const resolvers: Array<() => void> = [];
    const makeJob = (name: string, priority: number) =>
      scheduleRender(
        () =>
          new Promise<void>((resolve) => {
            order.push(`start:${name}`);
            resolvers.push(resolve);
          }),
        priority,
      );

    // Fill the 2 active slots.
    makeJob('active1', 1);
    makeJob('active2', 1);
    // Queue 3 jobs: low, cancelled high, high.
    const low = makeJob('low', 0);
    const cancelled = makeJob('cancelled', 5);
    const high = makeJob('high', 2);
    cancelled.cancel();

    // Finish active1 -> high should start before low, and cancelled is skipped.
    resolvers.shift()!();
    await Promise.resolve();
    await Promise.resolve();
    expect(order).toContain('start:high');
    expect(order).not.toContain('start:cancelled');

    // Drain remaining jobs.
    while (resolvers.length > 0) {
      resolvers.shift()!();
      await Promise.resolve();
    }
    await Promise.allSettled([low.promise, high.promise, cancelled.promise]);
    expect(order.indexOf('start:high')).toBeLessThan(order.indexOf('start:low'));
  });

  it('reuses existing URL when the same key is set twice without breaking retained images or leaking pendingRevoke', () => {
    const first = setCachedThumb('same', 'blob:first', 40, 100, 10);
    expect(first).toBe('blob:first');
    retainThumbUrl('blob:first');

    // Second render for the same key (e.g. SlidesPanel and SlideStrip racing).
    const second = setCachedThumb('same', 'blob:second', 40, 100, 10);
    expect(second).toBe('blob:first');
    expect(getCachedThumb('same')).toBe('blob:first');
    // The duplicate blob is revoked immediately; the retained blob stays alive with no pendingRevoke leak.
    expect(revoked).toEqual(['blob:second']);
    expect(getThumbCacheStats().pendingRevokes).toBe(0);
    expect(getThumbCacheStats().bytes).toBe(40);

    // Releasing the retained URL does not leave any orphaned entry or prematurely revoke it.
    releaseThumbUrl('blob:first');
    expect(revoked).toEqual(['blob:second']);
    expect(getThumbCacheStats().pendingRevokes).toBe(0);
  });
});

describe('thumbnail scheduling', () => {
  it('shares one thumbnail box between the Slides panel and the slide strip', async () => {
    const { SLIDE_THUMB_BOX } = await import('./thumbs');
    expect(SLIDE_THUMB_BOX).toBe(268);
  });

  it('afterPaint resolves via an idle slot, else a short timer, without running work synchronously', async () => {
    const { afterPaint } = await import('./thumbs');
    let ran = false;
    const p = afterPaint().then(() => {
      ran = true;
    });
    expect(ran).toBe(false);
    await p;
    expect(ran).toBe(true);
  });
});
