import type { Node, NodeInput } from '@archa/schema';
import { describe, expect, it } from 'vitest';
import { applyOps } from './apply';
import { ArchaDocument } from './document';
import { insertOpsFor } from './factory';
import { approxMeasure, clearMeasureCache, runLayout } from './layout';

function add(doc: ArchaDocument, input: Record<string, unknown>, parent: string): string {
  const { ops, rootId } = insertOpsFor(input as unknown as NodeInput, parent);
  applyOps(doc, ops);
  return rootId;
}

function snapshotNodes(doc: ArchaDocument) {
  return Object.fromEntries(
    [...doc.nodes.entries()]
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([id, n]) => [id, structuredClone(n)]),
  );
}

describe('incremental runLayout parity', () => {
  it('matches full layout after resizing a nested auto-layout child', () => {
    const doc = ArchaDocument.create('Nested layout');
    const root = doc.pages[0]!.rootId;
    const outer = add(
      doc,
      { type: 'frame', name: 'Outer', x: 100, y: 80, width: 400, height: 200, layout: 'column', gap: 16, padding: { top: 20, right: 20, bottom: 20, left: 20 }, sizing: { horizontal: 'fixed', vertical: 'hug' } },
      root,
    );
    const inner = add(
      doc,
      { type: 'frame', name: 'Inner', width: 200, height: 80, layout: 'row', gap: 12, sizing: { horizontal: 'hug', vertical: 'hug' } },
      outer,
    );
    const box = add(doc, { type: 'rect', name: 'Box', width: 100, height: 60 }, inner);
    const sib = add(doc, { type: 'text', name: 'Label', text: 'Hello world that wraps inside a column container', width: 220, fontSize: 18, textSizing: 'auto-height' }, outer);
    // Unrelated slide with its own connector
    const slide2 = add(doc, { type: 'frame', name: 'Slide 2', x: 800, y: 0, width: 600, height: 400 }, root);
    const s2a = add(doc, { type: 'rect', name: 'S2A', x: 20, y: 20, width: 80, height: 80 }, slide2);
    const s2b = add(doc, { type: 'rect', name: 'S2B', x: 200, y: 120, width: 80, height: 80 }, slide2);
    add(doc, { type: 'connector', name: 'S2Conn', start: { nodeId: s2a, x: 0, y: 0, side: 'auto' }, end: { nodeId: s2b, x: 0, y: 0, side: 'auto' } }, root);
    // Connector attached to the resized branch
    add(doc, { type: 'connector', name: 'MainConn', start: { nodeId: sib, x: 0, y: 0, side: 'auto' }, end: { nodeId: s2a, x: 0, y: 0, side: 'auto' } }, root);

    runLayout(doc);

    const incDoc = doc.clone();
    const fullDoc = doc.clone();

    const patch = { width: 260, height: 140 };
    incDoc.nodes.set(box, { ...incDoc.require(box), ...patch } as Node);
    fullDoc.nodes.set(box, { ...fullDoc.require(box), ...patch } as Node);

    runLayout(incDoc, [box]);
    runLayout(fullDoc);

    expect(snapshotNodes(incDoc)).toEqual(snapshotNodes(fullDoc));
  });

  it('matches full layout for multi-node group edit spanning free and layout frames', () => {
    const doc = ArchaDocument.create('Group layout');
    const root = doc.pages[0]!.rootId;
    const f1 = add(doc, { type: 'frame', name: 'F1', x: 0, y: 0, width: 500, height: 400, layout: 'row', gap: 10, sizing: { horizontal: 'hug', vertical: 'fixed' } }, root);
    const t1 = add(doc, { type: 'text', name: 'T1', text: 'First item', width: 120, fontSize: 20, textSizing: 'auto-width' }, f1);
    const f2 = add(doc, { type: 'frame', name: 'F2', x: 700, y: 0, width: 500, height: 400, layout: 'none' }, root);
    const r2 = add(doc, { type: 'rect', name: 'R2', x: 40, y: 40, width: 100, height: 100 }, f2);
    const r3 = add(doc, { type: 'rect', name: 'R3', x: 250, y: 120, width: 100, height: 100 }, f2);
    add(doc, { type: 'connector', name: 'C1', start: { nodeId: t1, x: 0, y: 0, side: 'auto' }, end: { nodeId: r2, x: 0, y: 0, side: 'auto' } }, root);
    add(doc, { type: 'connector', name: 'C2', start: { nodeId: r2, x: 0, y: 0, side: 'auto' }, end: { nodeId: r3, x: 0, y: 0, side: 'auto' } }, root);

    runLayout(doc);

    const incDoc = doc.clone();
    const fullDoc = doc.clone();

    incDoc.nodes.set(t1, { ...incDoc.require(t1), text: 'First item expanded longer text' } as Node);
    fullDoc.nodes.set(t1, { ...fullDoc.require(t1), text: 'First item expanded longer text' } as Node);
    incDoc.nodes.set(r2, { ...incDoc.require(r2), x: 80, y: 90, width: 160 } as Node);
    fullDoc.nodes.set(r2, { ...fullDoc.require(r2), x: 80, y: 90, width: 160 } as Node);

    runLayout(incDoc, [t1, r2]);
    runLayout(fullDoc);

    expect(snapshotNodes(incDoc)).toEqual(snapshotNodes(fullDoc));
  });

  it('matches full layout for grid frames and returns stable cached approxMeasure results', () => {
    clearMeasureCache();
    const doc = ArchaDocument.create('Grid layout');
    const root = doc.pages[0]!.rootId;
    const grid = add(
      doc,
      { type: 'frame', name: 'Grid', x: 0, y: 0, width: 400, height: 300, layout: 'row', wrap: 2, gap: 12, sizing: { horizontal: 'fixed', vertical: 'hug' } },
      root,
    );
    const items: string[] = [];
    for (let i = 0; i < 4; i++) {
      items.push(add(doc, { type: 'text', name: `Cell ${i}`, text: `Cell ${i} content wraps across lines`, width: 180, fontSize: 16, textSizing: 'auto-height', sizing: { horizontal: 'fill', vertical: 'hug' } }, grid));
    }

    runLayout(doc);

    const incDoc = doc.clone();
    const fullDoc = doc.clone();
    const target = items[2]!;
    incDoc.nodes.set(target, { ...incDoc.require(target), text: 'Updated cell text that is much longer and forces wrapping' } as Node);
    fullDoc.nodes.set(target, { ...fullDoc.require(target), text: 'Updated cell text that is much longer and forces wrapping' } as Node);

    runLayout(incDoc, [target]);
    runLayout(fullDoc);
    expect(snapshotNodes(incDoc)).toEqual(snapshotNodes(fullDoc));

    // Mutating the returned object from approxMeasure must not poison the cache.
    const node = incDoc.require(target) as Extract<Node, { type: 'text' }>;
    const first = approxMeasure(node, 180);
    const expected = { ...first };
    first.width = -999;
    first.height = -999;
    expect(approxMeasure(node, 180)).toEqual(expected);
  });

  it('invalidates approxMeasure cache when textCase, list, or curve changes', () => {
    clearMeasureCache();
    const doc = ArchaDocument.create('Measure cache key');
    const root = doc.pages[0]!.rootId;
    const tid = add(doc, { type: 'text', name: 'T', text: 'hello world', fontSize: 18, textSizing: 'auto-width' }, root);
    const base = doc.require(tid) as Extract<Node, { type: 'text' }>;

    const noneW = approxMeasure({ ...base, textCase: 'none', list: 'none', curve: 0 }).width;
    const upperW = approxMeasure({ ...base, textCase: 'upper', list: 'none', curve: 0 }).width;
    expect(upperW).toBeGreaterThan(noneW);

    const bulletW = approxMeasure({ ...base, textCase: 'none', list: 'bullet', curve: 0 }).width;
    const numberW = approxMeasure({ ...base, textCase: 'none', list: 'number', curve: 0 }).width;
    expect(bulletW).toBeGreaterThan(noneW);
    expect(numberW).toBeGreaterThan(noneW);

    const curved = approxMeasure({ ...base, textCase: 'none', list: 'none', curve: 50 });
    const flat = approxMeasure({ ...base, textCase: 'none', list: 'none', curve: 0 });
    expect(curved).not.toEqual(flat);
  });
});
