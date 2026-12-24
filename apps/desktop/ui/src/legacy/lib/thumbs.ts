import { useEffect, useState, type RefObject } from 'react';
import { subtreeHash } from '@archa/core';
import { renderNodeBlob } from '@archa/render';
import { select, useStore } from './store';

/*
 * Node thumbnails for the Slides / Components panels. Keyed by subtree hash, so a thumbnail
 * re-renders only when that node's content changes (a derivable cache: losing it costs a repaint).
 *
 * Uses a single shared ObjectURL LRU cache (shared by SlidesPanel and SlideStrip, revoking URLs
 * on eviction), a bounded priority concurrency queue (visible/selected slides first), and
 * `useInViewport` so decks with 10-11+ slides only rasterize visible thumbnails.
 */

const cache = new Map<string, string>();
const MAX_ENTRIES = 300;
const MAX_CONCURRENT = 2;

type QueueEntry = {
  priority: number;
  cancelled: boolean;
  start: () => void;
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

function scheduleRender<T>(
  fn: () => Promise<T>,
  priority = 1,
): { promise: Promise<T>; cancel: () => void } {
  let entry: QueueEntry | null = null;
  let cancelled = false;
  const promise = new Promise<T>((resolve, reject) => {
    const start = () => {
      if (cancelled) {
        reject(new Error('Thumbnail render cancelled'));
        return;
      }
      activeJobs += 1;
      fn()
        .then(resolve, reject)
        .finally(() => {
          activeJobs -= 1;
          pumpQueue();
        });
    };
    entry = { priority, cancelled: false, start };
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

function getCachedThumb(key: string): string | null {
  const hit = cache.get(key);
  if (hit === undefined) return null;
  // Refresh insertion order for LRU eviction.
  cache.delete(key);
  cache.set(key, hit);
  return hit;
}

function setCachedThumb(key: string, url: string): void {
  const prev = cache.get(key);
  if (prev && prev !== url && prev.startsWith('blob:')) {
    URL.revokeObjectURL(prev);
  }
  cache.delete(key);
  cache.set(key, url);
  while (cache.size > MAX_ENTRIES) {
    const oldestKey = cache.keys().next().value;
    if (!oldestKey) break;
    const oldestUrl = cache.get(oldestKey);
    cache.delete(oldestKey);
    if (oldestUrl && oldestUrl.startsWith('blob:')) {
      URL.revokeObjectURL(oldestUrl);
    }
  }
}

/** Clears cached thumbnail ObjectURLs and revokes them. */
export function clearThumbCache(): void {
  for (const url of cache.values()) {
    if (url.startsWith('blob:')) URL.revokeObjectURL(url);
  }
  cache.clear();
}

/** Tracks whether an element is currently in (or near) the viewport so offscreen slides stay lazy. */
export function useInViewport<T extends Element>(ref: RefObject<T | null>, rootMargin = '180px'): boolean {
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

export function useNodeThumb(nodeId: string, box: number, enabled = true, priority?: number): string | null {
  const doc = useStore((s) => s.doc);
  useStore((s) => s.rev);
  const hash = doc?.get(nodeId) ? subtreeHash(doc, nodeId) : null;
  const key = hash ? `${nodeId}:${hash}:${box}` : null;
  const [url, setUrl] = useState<string | null>(() => (key ? getCachedThumb(key) : null));
  const jobPriority = priority ?? (enabled ? 1 : 0);

  useEffect(() => {
    if (!doc || !key) return;
    const hit = getCachedThumb(key);
    if (hit) { setUrl(hit); return; }
    if (!enabled) return;
    let live = true;
    let cancelJob: (() => void) | null = null;
    // Debounced so a drag or an agent burst does not repaint every thumbnail per op.
    const t = setTimeout(() => {
      const n = doc.get(nodeId);
      if (!n || !live) return;
      const scale = Math.min(2, (box * 2) / Math.max(1, n.width, n.height));
      const job = scheduleRender(() => renderNodeBlob(doc, nodeId, scale, 'png'), jobPriority);
      cancelJob = job.cancel;
      void job.promise.then((blob) => {
        const objectUrl = URL.createObjectURL(blob);
        setCachedThumb(key, objectUrl);
        if (live) setUrl(objectUrl);
      }).catch(() => { /* cancelled or node deleted mid-render: keep previous thumbnail */ });
    }, 250);
    return () => { live = false; clearTimeout(t); cancelJob?.(); };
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
  const zoom = Math.min(4, Math.max(0.02, Math.min((el.clientWidth - pad * 2) / Math.max(1, b.width), (el.clientHeight - pad * 2) / Math.max(1, b.height))));
  useStore.setState({ camera: { zoom, x: el.clientWidth / 2 - (b.x + b.width / 2) * zoom, y: el.clientHeight / 2 - (b.y + b.height / 2) * zoom } });
}
