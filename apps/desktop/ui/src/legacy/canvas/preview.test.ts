import { applyOps, ArchaDocument, insertOpsFor } from '@archa/core';
import type { NodeInput } from '@archa/schema';
import { describe, expect, it, vi } from 'vitest';
import { abandonPreview, PreviewTracker } from './preview';

function deck() {
  const doc = ArchaDocument.create('t');
  const root = doc.pages[0]!.rootId;
  const add = (input: Record<string, unknown>, parent: string) => {
    const { ops, rootId } = insertOpsFor(input as unknown as NodeInput, parent);
    applyOps(doc, ops);
    return rootId;
  };
  const a = add({ type: 'frame', name: 'A', x: 0, y: 0, width: 400, height: 300 }, root);
  const b = add({ type: 'frame', name: 'B', x: 500, y: 0, width: 400, height: 300 }, root);
  const c = add({ type: 'frame', name: 'C', x: 1000, y: 0, width: 400, height: 300 }, root);
  const inner = add({ type: 'rect', name: 'R', x: 10, y: 10, width: 50, height: 50 }, a);
  return { doc, root, a, b, c, inner, add };
}

describe('PreviewTracker', () => {
  it('take() reads and clears the flag so a new gesture is not affected by an old release', () => {
    const p = new PreviewTracker();
    expect(p.take()).toBe(false);
    p.mark();
    expect(p.take()).toBe(true);
    p.mark(); // a new gesture started while the old release awaits its commit
    expect(p.isDirty).toBe(true);
    expect(p.take()).toBe(true);
    expect(p.isDirty).toBe(false);
  });

  it('marks only the top-level frames holding touched layers', () => {
    const { doc, root, a, inner } = deck();
    const p = new PreviewTracker();
    expect([...p.staleTopLevels(doc, root, [inner])]).toEqual([a]);
  });

  it('adds the owners of connectors, and rescans only when the document changed', () => {
    const { doc, root, a, b, c, add } = deck();
    const conn = add({ type: 'connector', name: 'L', start: { nodeId: null, side: 'auto', x: 0, y: 0 }, end: { nodeId: null, side: 'auto', x: 5, y: 5 }, strokes: [] }, c);
    const p = new PreviewTracker();
    expect([...p.staleTopLevels(doc, root, [a])].sort()).toEqual([a, c].sort());
    const scan = vi.spyOn(doc.nodes, 'values');
    p.staleTopLevels(doc, root, [b]);
    p.staleTopLevels(doc, root, [b]);
    expect(scan).not.toHaveBeenCalled();
    doc.revision += 1; // a commit landed
    p.staleTopLevels(doc, root, [b]);
    expect(scan).toHaveBeenCalledTimes(1);
    expect(doc.get(conn)?.type).toBe('connector');
  });
});

describe('abandonPreview', () => {
  it('reloads the mirror from the core when the preview edited it', () => {
    const p = new PreviewTracker();
    p.mark();
    const hooks = { invalidateAll: vi.fn(), resync: vi.fn(), redraw: vi.fn() };
    abandonPreview(p, hooks);
    expect(hooks.invalidateAll).toHaveBeenCalledOnce();
    expect(hooks.resync).toHaveBeenCalledOnce();
    expect(hooks.redraw).not.toHaveBeenCalled();
    expect(p.isDirty).toBe(false);
  });

  it('only repaints when nothing was edited (marquee, create, a press without movement)', () => {
    const hooks = { invalidateAll: vi.fn(), resync: vi.fn(), redraw: vi.fn() };
    abandonPreview(new PreviewTracker(), hooks);
    expect(hooks.resync).not.toHaveBeenCalled();
    expect(hooks.redraw).toHaveBeenCalledOnce();
  });
});
