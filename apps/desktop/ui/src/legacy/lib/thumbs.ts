import { subtreeHash } from '@archa/core';
import { renderNodeBlob } from '@archa/render';
import { type RefObject, useEffect, useState } from 'react';
import { select, useStore } from './store';

/*
 * Node thumbnails for the Slides / Components panels. Keyed by subtree hash, so a thumbnail
 * re-renders only when that node's content changes (a derivable cache: losing it costs a repaint).
 *
 * Uses a single shared ObjectURL LRU cache (shared by SlidesPanel and SlideStrip, revoking URLs
 * on eviction), a bounded priority concurrency queue (visible/selected slides first), and
 * `useInViewport` so decks with 10-11+ slides only rasterize visible thumbnails.
 */

type ThumbEntry = {
  url: string;
  bytes: number;
  refCount: number;
};

const cache = new Map<string, ThumbEntry>();
const pendingRevoke = new Map<string, ThumbEntry>();
let totalBytes = 0;

export const MAX_THUMB_ENTRIES = 300;
export const MAX_THUMB_BYTES = 32 * 1024 * 1024;
/** Box (px) every slide thumbnail is rendered for, so the Slides panel and the slide-view strip share one cached bitmap per slide. */
export const SLIDE_THUMB_BOX = 268;
const MAX_CONCURRENT = 2;

/** Resolves after the browser had a chance to paint (idle slot, capped), so a thumbnail raster never lands in the frame that opened a panel. */
export function afterPaint(maxWaitMs = 120): Promise<void> {
  return new Promise((resolve) => {
    const ric = (
      globalThis as { requestIdleCallback?: (cb: () => void, o?: { timeout: number }) => number }
    ).requestIdleCallback;
    if (ric) ric(() => resolve(), { timeout: maxWaitMs });
    else setTimeout(resolve, 16);
  });
}

type QueueEntry = {
  priority: number;
  cancelled: boolean;
  start: () => void;
  abort: () => void;
};

let activeJobs = 0;
const queue: QueueEntry[] = [];

function pumpQueue(): void {
  while (activeJobs < MAX_CONCURRENT && queue.length > 0) {
    let bestIdx = -1;
    let bestPriority = -Infinity;
    for (let i = 0; i < queue.length; i++) {
      const entry = queue[i]!;
      if (entry.cancelled) {
        queue.splice(i, 1);
        i--;
        entry.abort();
        continue;
      }
      if (entry.priority > bestPriority) {
        bestPriority = entry.priority;
        bestIdx = i;
      }
    }
    if (bestIdx < 0) return;
    const [next] = queue.splice(bestIdx, 1);
    next!.start();
  }
}

export function scheduleRender<T>(
  fn: () => Promise<T>,
  priority = 1,
): { promise: Promise<T>; cancel: () => void } {
  let entry: QueueEntry | null = null;
  let cancelled = false;
  let settled = false;
  const promise = new Promise<T>((resolve, reject) => {
    const abort = () => {
      if (settled) return;
      settled = true;
      reject(new Error('Thumbnail render cancelled'));
    };
    const start = () => {
      if (cancelled) {
        abort();
        return;
      }
      activeJobs += 1;
      fn()
        .then(
          (val) => {
            if (!settled) {
              settled = true;
              resolve(val);
            }
          },
          (err) => {
            if (!settled) {
              settled = true;
              reject(err);
            }
          },
        )
        .finally(() => {
          activeJobs -= 1;
          pumpQueue();
        });
    };
    entry = { priority, cancelled: false, start, abort };
    if (activeJobs < MAX_CONCURRENT) start();
    else queue.push(entry);
  });
  return {
    promise,
    cancel: () => {
      cancelled = true;
      if (entry) entry.cancelled = true;
    },
  };
}

function revokeIfBlob(url: string): void {
  if (url.startsWith('blob:')) URL.revokeObjectURL(url);
}

function evictEntry(key: string, entry: ThumbEntry): void {
  cache.delete(key);
  totalBytes -= entry.bytes;
  if (entry.refCount <= 0) {
    revokeIfBlob(entry.url);
  } else {
    // Defer revoking while an <img> still references this URL.
    pendingRevoke.set(entry.url, entry);
  }
}

function trimCache(maxBytes = MAX_THUMB_BYTES, maxEntries = MAX_THUMB_ENTRIES): void {
  while (cache.size > maxEntries || totalBytes > maxBytes) {
    const oldestKey = cache.keys().next().value;
    if (!oldestKey) break;
    const oldest = cache.get(oldestKey);
    if (!oldest) break;
    evictEntry(oldestKey, oldest);
  }
}

export function getCachedThumb(key: string): string | null {
  const hit = cache.get(key);
  if (!hit) return null;
  // Refresh insertion order for LRU eviction.
  cache.delete(key);
  cache.set(key, hit);
  return hit.url;
}

export function setCachedThumb(
  key: string,
  url: string,
  bytes: number,
  maxBytes = MAX_THUMB_BYTES,
  maxEntries = MAX_THUMB_ENTRIES,
): string {
  const prev = cache.get(key);
  if (prev) {
    // Reuse the existing cached URL when two panels race to render the same key:
    // avoids revoking an URL that another <img> may display and avoids leaking refCount.
    if (prev.url !== url) {
      revokeIfBlob(url);
    }
    cache.delete(key);
    cache.set(key, prev);
    return prev.url;
  }
  const entry: ThumbEntry = { url, bytes: Math.max(0, bytes), refCount: 0 };
  cache.set(key, entry);
  totalBytes += entry.bytes;
  trimCache(maxBytes, maxEntries);
  return entry.url;
}

/** Increments ref count for a displayed ObjectURL so LRU eviction defers `revokeObjectURL`. */
export function retainThumbUrl(url: string | null): void {
  if (!url) return;
  const pending = pendingRevoke.get(url);
  if (pending) {
    pending.refCount += 1;
    return;
  }
  for (const entry of cache.values()) {
    if (entry.url === url) {
      entry.refCount += 1;
      return;
    }
  }
}

/** Decrements ref count for a displayed ObjectURL and revokes it if it was already evicted. */
export function releaseThumbUrl(url: string | null): void {
  if (!url) return;
  const pending = pendingRevoke.get(url);
  if (pending) {
    pending.refCount = Math.max(0, pending.refCount - 1);
    if (pending.refCount === 0) {
      pendingRevoke.delete(url);
      revokeIfBlob(url);
    }
    return;
  }
  for (const entry of cache.values()) {
    if (entry.url === url) {
      entry.refCount = Math.max(0, entry.refCount - 1);
      return;
    }
  }
}

export function getThumbCacheStats(): { entries: number; bytes: number; pendingRevokes: number } {
  return { entries: cache.size, bytes: totalBytes, pendingRevokes: pendingRevoke.size };
}

/** Clears cached thumbnail ObjectURLs and revokes unreferenced ones immediately. */
export function clearThumbCache(): void {
  for (const [key, entry] of [...cache.entries()]) {
    evictEntry(key, entry);
  }
}

/** Tracks whether an element is currently in (or near) the viewport so offscreen slides stay lazy. */
export function useInViewport<T extends Element>(
  ref: RefObject<T | null>,
  rootMargin = '180px',
): boolean {
  const [visible, setVisible] = useState(() => typeof IntersectionObserver === 'undefined');

  useEffect(() => {
    const el = ref.current;
    if (!el || typeof IntersectionObserver === 'undefined') {
      setVisible(true);
      return;
    }
    const io = new IntersectionObserver(
      (entries) => {
        setVisible(entries.some((e) => e.isIntersecting));
      },
      { rootMargin },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [ref, rootMargin]);

  return visible;
}

export function useNodeThumb(
  nodeId: string,
  box: number,
  enabled = true,
  priority?: number,
): string | null {
  const doc = useStore((s) => s.doc);
  useStore((s) => s.rev);
  const hash = doc?.get(nodeId) ? subtreeHash(doc, nodeId) : null;
  const key = hash ? `${nodeId}:${hash}:${box}` : null;
  const [url, setUrl] = useState<string | null>(() => (key ? getCachedThumb(key) : null));
  const jobPriority = priority ?? (enabled ? 1 : 0);

  useEffect(() => {
    retainThumbUrl(url);
    return () => releaseThumbUrl(url);
  }, [url]);

  useEffect(() => {
    if (!doc || !key) return;
    const hit = getCachedThumb(key);
    if (hit) {
      setUrl(hit);
      return;
    }
    if (!enabled) return;
    let live = true;
    let cancelJob: (() => void) | null = null;
    // Debounced so a drag or an agent burst does not repaint every thumbnail per op.
    const t = setTimeout(() => {
      const n = doc.get(nodeId);
      if (!n || !live) return;
      const scale = Math.min(2, (box * 2) / Math.max(1, n.width, n.height));
      const job = scheduleRender(async () => {
        await afterPaint();
        if (!live) throw new Error('Thumbnail render cancelled');
        return renderNodeBlob(doc, nodeId, scale, 'png');
      }, jobPriority);
      cancelJob = job.cancel;
      void job.promise
        .then((blob) => {
          const objectUrl = URL.createObjectURL(blob);
          const cachedUrl = setCachedThumb(key, objectUrl, blob.size);
          if (live) setUrl(cachedUrl);
        })
        .catch(() => {
          /* cancelled or node deleted mid-render: keep previous thumbnail */
        });
    }, 250);
    return () => {
      live = false;
      clearTimeout(t);
      cancelJob?.();
    };
  }, [doc, key, nodeId, box, enabled, jobPriority]);

  return url;
}

/** Select a node and zoom the canvas so it fills the view with some margin. */
export function revealNode(id: string) {
  const { doc } = useStore.getState();
  const el = document.querySelector('[data-canvas-host]');
  if (!doc?.get(id) || !el) return;
  select([id]);
  const b = doc.worldBounds(id);
  const pad = 80;
  const zoom = Math.min(
    4,
    Math.max(
      0.02,
      Math.min(
        (el.clientWidth - pad * 2) / Math.max(1, b.width),
        (el.clientHeight - pad * 2) / Math.max(1, b.height),
      ),
    ),
  );
  useStore.setState({
    camera: {
      zoom,
      x: el.clientWidth / 2 - (b.x + b.width / 2) * zoom,
      y: el.clientHeight / 2 - (b.y + b.height / 2) * zoom,
    },
  });
}
