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

  it('matches full layout when auto-height text pushes siblings down', () => {
    const doc = ArchaDocument.create('Auto-height push');
    const root = doc.pages[0]!.rootId;
    const col = add(
      doc,
      { type: 'frame', name: 'Col', x: 10, y: 10, width: 220, height: 100, layout: 'column', gap: 12, padding: { top: 8, right: 8, bottom: 8, left: 8 }, sizing: { horizontal: 'fixed', vertical: 'hug' } },
      root,
    );
    const body = add(doc, { type: 'text', name: 'Body', text: 'Short', width: 204, fontSize: 16, textSizing: 'auto-height' }, col);
    const footer = add(doc, { type: 'rect', name: 'Footer', width: 204, height: 40 }, col);
    runLayout(doc);
    const footerBeforeY = doc.require(footer).y;

    const incDoc = doc.clone();
    const fullDoc = doc.clone();
    const longText = 'This paragraph is long enough to wrap across multiple lines and push the footer sibling down.';
    incDoc.nodes.set(body, { ...incDoc.require(body), text: longText } as Node);
    fullDoc.nodes.set(body, { ...fullDoc.require(body), text: longText } as Node);

    runLayout(incDoc, [body]);
    runLayout(fullDoc);

    expect(incDoc.require(footer).y).toBeGreaterThan(footerBeforeY);
    expect(snapshotNodes(incDoc)).toEqual(snapshotNodes(fullDoc));
  });

  it('matches full layout for a hug frame chain separated by a group', () => {
    const doc = ArchaDocument.create('Group chain');
    const root = doc.pages[0]!.rootId;
    const outer = add(doc, { type: 'frame', name: 'Outer', x: 0, y: 0, width: 300, height: 200, layout: 'column', gap: 8, sizing: { horizontal: 'hug', vertical: 'hug' } }, root);
    const grp = add(doc, { type: 'group', name: 'MidGroup', x: 0, y: 0, width: 150, height: 80 }, outer);
    const inner = add(doc, { type: 'frame', name: 'Inner', width: 150, height: 80, layout: 'row', gap: 6, sizing: { horizontal: 'hug', vertical: 'hug' } }, grp);
    const leaf = add(doc, { type: 'rect', name: 'Leaf', width: 60, height: 40 }, inner);
    add(doc, { type: 'rect', name: 'Sib', width: 80, height: 20 }, outer);
    runLayout(doc);

    const incDoc = doc.clone();
    const fullDoc = doc.clone();
    incDoc.nodes.set(leaf, { ...incDoc.require(leaf), width: 200, height: 120 } as Node);
    fullDoc.nodes.set(leaf, { ...fullDoc.require(leaf), width: 200, height: 120 } as Node);

    runLayout(incDoc, [leaf]);
    runLayout(fullDoc);
    expect(snapshotNodes(incDoc)).toEqual(snapshotNodes(fullDoc));
  });

  it('matches full layout across multiple pages and cross-subtree connectors', () => {
    const doc = ArchaDocument.create('Multi-page');
    const root1 = doc.pages[0]!.rootId;
    const root2 = 'page-root-2';
    const page1 = doc.require(root1) as Extract<Node, { type: 'page' }>;
    doc.nodes.set(root2, { ...page1, id: root2, name: 'Page 2', children: [] } as Node);
    doc.pages.push({ id: 'page-2', name: 'Page 2', rootId: root2 });

    const a = add(doc, { type: 'rect', name: 'A', x: 20, y: 20, width: 80, height: 60 }, root1);
    const bWrap = add(doc, { type: 'frame', name: 'BWrap', x: 400, y: 100, width: 200, height: 200 }, root1);
    const b = add(doc, { type: 'rect', name: 'B', x: 10, y: 10, width: 80, height: 60 }, bWrap);
    add(doc, { type: 'connector', name: 'Cross', start: { nodeId: a, x: 0, y: 0, side: 'auto' }, end: { nodeId: b, x: 0, y: 0, side: 'auto' } }, root1);

    const p2Col = add(doc, { type: 'frame', name: 'P2Col', x: 0, y: 0, width: 200, height: 100, layout: 'column', gap: 10, sizing: { horizontal: 'fixed', vertical: 'hug' } }, root2);
    add(doc, { type: 'rect', name: 'P2Item', width: 100, height: 40 }, p2Col);
    runLayout(doc);

    const incDoc = doc.clone();
    const fullDoc = doc.clone();
    incDoc.nodes.set(a, { ...incDoc.require(a), x: 150, y: 220 } as Node);
    fullDoc.nodes.set(a, { ...fullDoc.require(a), x: 150, y: 220 } as Node);

    runLayout(incDoc, [a]);
    runLayout(fullDoc);
    expect(snapshotNodes(incDoc)).toEqual(snapshotNodes(fullDoc));
  });

  it('matches full layout on node deletion (fallback) and reparenting', () => {
    const doc = ArchaDocument.create('Delete and reparent');
    const root = doc.pages[0]!.rootId;
    const p1 = add(doc, { type: 'frame', name: 'P1', x: 0, y: 0, width: 240, height: 100, layout: 'column', gap: 8, sizing: { horizontal: 'fixed', vertical: 'hug' } }, root);
    const n1 = add(doc, { type: 'rect', name: 'N1', width: 100, height: 40 }, p1);
    const n2 = add(doc, { type: 'rect', name: 'N2', width: 100, height: 40 }, p1);
    const p2 = add(doc, { type: 'frame', name: 'P2', x: 400, y: 0, width: 240, height: 100, layout: 'column', gap: 8, sizing: { horizontal: 'fixed', vertical: 'hug' } }, root);
    add(doc, { type: 'connector', name: 'Conn', start: { nodeId: n1, x: 0, y: 0, side: 'auto' }, end: { nodeId: n2, x: 0, y: 0, side: 'auto' } }, root);
    runLayout(doc);

    // Delete n1: passing [n1] triggers full-layout fallback.
    const delInc = doc.clone();
    const delFull = doc.clone();
    for (const d of [delInc, delFull]) {
      const parent = d.require(p1) as Extract<Node, { type: 'frame' }>;
      d.nodes.set(p1, { ...parent, children: parent.children.filter((c) => c !== n1) } as Node);
      d.nodes.delete(n1);
    }
    runLayout(delInc, [n1]);
    runLayout(delFull);
    expect(snapshotNodes(delInc)).toEqual(snapshotNodes(delFull));

    // Reparent n2 from p1 to p2: pass [p1, p2].
    const repInc = doc.clone();
    const repFull = doc.clone();
    for (const d of [repInc, repFull]) {
      const oldP = d.require(p1) as Extract<Node, { type: 'frame' }>;
      const newP = d.require(p2) as Extract<Node, { type: 'frame' }>;
      d.nodes.set(p1, { ...oldP, children: oldP.children.filter((c) => c !== n2) } as Node);
      d.nodes.set(p2, { ...newP, children: [...newP.children, n2] } as Node);
      d.nodes.set(n2, { ...d.require(n2), parentId: p2 } as Node);
    }
    runLayout(repInc, [p1, p2]);
    runLayout(repFull);
    expect(snapshotNodes(repInc)).toEqual(snapshotNodes(repFull));
  });
});
