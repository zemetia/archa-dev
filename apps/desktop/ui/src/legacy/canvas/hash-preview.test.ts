import { applyOps, ArchaDocument, contentHash, invalidateSubtreeHash, subtreeHash } from '@archa/core';
import { FrameBitmapCache } from '@archa/render';
import { nodeSchema } from '@archa/schema';
import { describe, expect, it } from 'vitest';

function makeFrameWithChild(): { doc: ArchaDocument; frameId: string; childId: string } {
  const doc = ArchaDocument.create('Hash test');
  const rootId = doc.pages[0]!.rootId;
  const frameId = 'frame-1';
  const childId = 'rect-1';
  applyOps(doc, [
    {
      op: 'insert',
      parentId: rootId,
      node: nodeSchema.parse({
        type: 'frame',
        id: frameId,
        name: 'Slide 1',
        parentId: rootId,
        x: 0,
        y: 0,
        width: 800,
        height: 600,
        children: [],
      }),
    },
    {
      op: 'insert',
      parentId: frameId,
      node: nodeSchema.parse({
        type: 'rect',
        id: childId,
        name: 'Box',
        parentId: frameId,
        x: 10,
        y: 20,
        width: 100,
        height: 80,
      }),
    },
  ]);
  doc.revision = 1;
  return { doc, frameId, childId };
}

describe('subtreeHash memoization and preview invalidation (P0)', () => {
  it('updates frame contentHash when a child is mutated via preview without bumping revision', () => {
    const { doc, frameId, childId } = makeFrameWithChild();
    const child = doc.get(childId)!;

    const beforeSubtree = subtreeHash(doc, childId);
    const beforeFrame = contentHash(doc, frameId);

    // Mutate child directly in place (simulating drag preview without revision bump).
    child.x = 100;

    // While memoized and not invalidated, subtreeHash returns the cached value.
    expect(subtreeHash(doc, childId)).toBe(beforeSubtree);
    expect(contentHash(doc, frameId)).toBe(beforeFrame);

    // Preview invalidation on the touched child walks up to its parent frame.
    invalidateSubtreeHash(doc, [childId]);
    expect(subtreeHash(doc, childId)).not.toBe(beforeSubtree);
    expect(contentHash(doc, frameId)).not.toBe(beforeFrame);
  });

  it('invalidates descendant subtree hashes when FrameBitmapCache.invalidate([frameId], doc) is called', () => {
    const { doc, frameId, childId } = makeFrameWithChild();
    const child = doc.get(childId)!;
    const cache = new FrameBitmapCache();

    // Prime memoized hashes.
    const beforeFrame = contentHash(doc, frameId);
    expect(beforeFrame).toBeTruthy();

    // Mutate child without revision bump, then invalidate only the top-level frame id.
    child.y += 40;
    cache.invalidate([frameId], doc);
    expect(contentHash(doc, frameId)).not.toBe(beforeFrame);
  });

  it('automatically resets memoized hashes when doc.revision increments', () => {
    const { doc, frameId, childId } = makeFrameWithChild();
    const child = doc.get(childId)!;

    const before = contentHash(doc, frameId);
    child.x += 25;
    doc.revision += 1;
    expect(contentHash(doc, frameId)).not.toBe(before);
  });

  it('invalidates cleanly through FrameBitmapCache.invalidate() with no args after tracking doc', () => {
    const { doc, frameId, childId } = makeFrameWithChild();
    const child = doc.get(childId)!;
    const cache = new FrameBitmapCache();

    const before = contentHash(doc, frameId);
    child.x += 55;
    cache.invalidate(undefined, doc);
    expect(contentHash(doc, frameId)).not.toBe(before);
  });
});
