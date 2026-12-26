import { contentHash, invalidateSubtreeHash, type ArchaDocument } from '@archa/core';
import { drawNode } from './draw';
import type { DrawQuality } from './quality';

type Entry = { key: string; hash: string; bucket: number; canvas: OffscreenCanvas; bytes: number; quality: DrawQuality };

const MB = 1024 * 1024;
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
  private lastDoc: ArchaDocument | null = null;
  private hashes = new Map<string, string>();
  private bakedAt = new WeakMap<OffscreenCanvas, number>();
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
    this.budgetBytes = target;
    this.evict();
  }

  /** Current budget in bytes. */
  get budget(): number {
    return this.budgetBytes;
  }

  /** Recomputes subtree hashes only when the document revision changed. */
  private hashFor(doc: ArchaDocument, id: string): string {
    if (this.lastDoc !== doc || this.hashRevision !== doc.revision) {
      this.hashes.clear();
      this.lastDoc = doc;
      this.hashRevision = doc.revision;
    }
    let h = this.hashes.get(id);
    if (!h) {
      h = contentHash(doc, id);
      this.hashes.set(id, h);
    }
    return h;
  }

  /** Zoom bucket a cached bitmap was baked at (a gesture may draw one baked coarser than the request). */
  bucketOf(canvas: OffscreenCanvas): number | undefined {
    return this.bakedAt.get(canvas);
  }

  /**
   * Returns a bitmap of the node at `bucket` scale, or null when too large to cache.
   * During an interactive gesture any bitmap of the same content (same hash) is reused at whatever
   * scale it was baked, and a miss is baked at half the scale: zooming/panning never pays a full-size
   * bake per step. Full quality demands the exact bucket again, so the picture settles identically.
   */
  get(doc: ArchaDocument, nodeId: string, bucket: number, quality: DrawQuality = 'full'): OffscreenCanvas | null {
    const node = doc.get(nodeId);
    if (!node) return null;
    const bakeBucket = quality === 'interactive' ? Math.max(1 / 16, bucket / 2) : bucket;
    const w = Math.ceil(node.width * bakeBucket) + 2;
    const h = Math.ceil(node.height * bakeBucket) + 2;
    const entryBytes = w * h * 4;
    const maxEntryBytes = Math.min(MAX_ENTRY_PIXELS * 4, this.budgetBytes * 0.5);
    if (w < 1 || h < 1 || w * h > MAX_ENTRY_PIXELS || entryBytes > maxEntryBytes) return null;
    const hash = this.hashFor(doc, nodeId);
    const hit = this.entries.get(nodeId);
    const sameContent = hit !== undefined && hit.hash === hash;
    // Full request: exact bucket at full quality. Gesture request: any bitmap of the same content.
    if (hit && sameContent && (quality === 'interactive' || (hit.quality === 'full' && hit.bucket === bucket))) {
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
    ctx.scale(bakeBucket, bakeBucket);
    ctx.translate(-node.x, -node.y);
    drawNode(ctx, doc, node, undefined, quality);
    if (hit) {
      this.bytes -= hit.bytes;
      this.entries.delete(nodeId);
    }
    this.bakedAt.set(canvas, bakeBucket);
    const entry: Entry = { key: `${hash}@${bakeBucket}`, hash, bucket: bakeBucket, canvas, bytes: entryBytes, quality };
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
  invalidate(ids?: Iterable<string>, doc?: ArchaDocument) {
    const targetDoc = doc ?? this.lastDoc;
    if (!ids) {
      this.hashRevision = -1;
      if (targetDoc) invalidateSubtreeHash(targetDoc);
      return;
    }
    for (const id of ids) this.hashes.delete(id);
    if (targetDoc) invalidateSubtreeHash(targetDoc, ids, true);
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
