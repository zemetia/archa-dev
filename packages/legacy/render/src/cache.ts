import { contentHash, type ArchaDocument } from '@archa/core';
import { drawNode } from './draw';
import { getDrawQuality, type DrawQuality } from './quality';

type Entry = { key: string; canvas: OffscreenCanvas; bytes: number; quality: DrawQuality };

const MB = 1024 * 1024;
const MIN_BUDGET_BYTES = 128 * MB;
const MAX_BUDGET_BYTES = 512 * MB;
const MAX_ENTRY_PIXELS = 4096 * 4096;

function defaultBudgetBytes(): number {
  const nav = typeof navigator !== 'undefined' ? (navigator as Navigator & { deviceMemory?: number }) : undefined;
  const memGb = nav?.deviceMemory;
  if (typeof memGb === 'number' && memGb > 0) {
    if (memGb <= 4) return 256 * MB;
    if (memGb >= 8) return 512 * MB;
    return 384 * MB;
  }
  return 256 * MB;
}

/**
 * Bitmap cache for top-level frames (blueprint CACHE/01, layer L4).
 * Key = subtreeHash + zoom bucket, so panning and unrelated edits never repaint a frame.
 * Uses Map insertion order for O(1) LRU touch and O(k) eviction without sorting.
 */
export class FrameBitmapCache {
  private entries = new Map<string, Entry>();
  private bytes = 0;
  private hashRevision = -1;
  private hashes = new Map<string, string>();
  private budgetBytes: number;
  private readonly adaptive: boolean;
  hits = 0;
  misses = 0;
  evictions = 0;

  constructor(budgetBytes?: number) {
    this.adaptive = budgetBytes === undefined;
    this.budgetBytes = budgetBytes ?? defaultBudgetBytes();
  }

  /** Scales the budget to the current viewport & DPR when constructed with the default adaptive budget. */
  adaptBudget(viewport: { width: number; height: number }, dpr: number): void {
    if (!this.adaptive) return;
    const screenBytes = Math.max(1, viewport.width * dpr) * Math.max(1, viewport.height * dpr) * 4;
    // Enough for ~12 viewport-sized HiDPI frames (e.g. a 10–12 slide deck) within safe memory bounds.
    const target = Math.max(defaultBudgetBytes(), Math.min(MAX_BUDGET_BYTES, Math.round(screenBytes * 12)));
    this.budgetBytes = Math.max(MIN_BUDGET_BYTES, Math.min(MAX_BUDGET_BYTES, target));
    this.evict();
  }

  /** Current budget in bytes. */
  get budget(): number {
    return this.budgetBytes;
  }

  /** Recomputes subtree hashes only when the document revision changed. */
  private hashFor(doc: ArchaDocument, id: string): string {
    if (this.hashRevision !== doc.revision) {
      this.hashes.clear();
      this.hashRevision = doc.revision;
    }
    let h = this.hashes.get(id);
    if (!h) {
      h = contentHash(doc, id);
      this.hashes.set(id, h);
    }
    return h;
  }

  /** Returns a bitmap of the node at `bucket` scale, or null when too large to cache. */
  get(doc: ArchaDocument, nodeId: string, bucket: number): OffscreenCanvas | null {
    const node = doc.get(nodeId);
    if (!node) return null;
    const w = Math.ceil(node.width * bucket) + 2;
    const h = Math.ceil(node.height * bucket) + 2;
    const entryBytes = w * h * 4;
    const maxEntryBytes = Math.min(MAX_ENTRY_PIXELS * 4, this.budgetBytes * 0.5);
    if (w < 1 || h < 1 || w * h > MAX_ENTRY_PIXELS || entryBytes > maxEntryBytes) return null;
    const requested = getDrawQuality();
    const key = `${this.hashFor(doc, nodeId)}@${bucket}`;
    const hit = this.entries.get(nodeId);
    // Reuse a full-quality bitmap during interactive gestures; re-bake interactive entries once back at full quality.
    if (hit && hit.key === key && (hit.quality === 'full' || hit.quality === requested)) {
      // Move to most-recently-used tail in O(1) using Map insertion order.
      this.entries.delete(nodeId);
      this.entries.set(nodeId, hit);
      this.hits++;
      return hit.canvas;
    }
    this.misses++;
    const canvas = hit && hit.canvas.width === w && hit.canvas.height === h ? hit.canvas : new OffscreenCanvas(w, h);
    const ctx = canvas.getContext('2d')!;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, w, h);
    ctx.scale(bucket, bucket);
    ctx.translate(-node.x, -node.y);
    drawNode(ctx, doc, node);
    if (hit) {
      this.bytes -= hit.bytes;
      this.entries.delete(nodeId);
    }
    const entry: Entry = { key, canvas, bytes: entryBytes, quality: requested };
    this.entries.set(nodeId, entry);
    this.bytes += entry.bytes;
    this.evict();
    return canvas;
  }

  private evict() {
    if (this.bytes <= this.budgetBytes) return;
    const target = this.budgetBytes * 0.8;
    // Map iterates in insertion order: oldest (least recently used) entries come first.
    for (const [id, e] of this.entries) {
      if (this.bytes <= target) break;
      this.entries.delete(id);
      this.bytes -= e.bytes;
      this.evictions++;
    }
  }

  /**
   * Forget memoised hashes after the mirror was edited without a revision bump (drag previews, live sliders).
   * With ids (the top-level nodes whose subtree changed) only those are rehashed; without, every one is.
   */
  invalidate(ids?: Iterable<string>) {
    if (!ids) {
      this.hashRevision = -1;
      return;
    }
    for (const id of ids) this.hashes.delete(id);
  }

  stats() {
    return { entries: this.entries.size, mb: Math.round(this.bytes / MB), hits: this.hits, misses: this.misses, evictions: this.evictions };
  }

  clear() {
    this.entries.clear();
    this.bytes = 0;
  }
}

/** Power-of-two zoom bucket so small zoom changes reuse bitmaps (blueprint CACHE/02). */
export const zoomBucket = (zoom: number, dpr: number) => {
  const z = zoom * dpr;
  return Math.min(8, Math.max(1 / 16, 2 ** Math.ceil(Math.log2(z))));
};

/** Caps zoom bucket for off-screen or thumbnail-only frames so they do not crowd visible HiDPI slides. */
export const adaptiveZoomBucket = (zoom: number, dpr: number, opts?: { visible?: boolean; thumbnail?: boolean }) => {
  const base = zoomBucket(zoom, dpr);
  if (opts?.thumbnail) return Math.min(base, 0.5);
  if (opts?.visible === false) return Math.min(base, 0.25);
  return base;
};
