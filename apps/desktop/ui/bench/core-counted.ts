// Bench-only alias of `@archa/core`: identical exports, but `runLayout` calls made by the canvas are counted and timed.
import {
  type ArchaDocument,
  runLayout as realRunLayout,
} from '../../../../packages/legacy/core/src/index';

export * from '../../../../packages/legacy/core/src/index';

export const layoutCounter = {
  calls: 0,
  incrementalCalls: 0,
  fullCalls: 0,
  totalMs: 0,
  nodesVisited: 0,
};

function countSubtree(doc: ArchaDocument, ids: Iterable<string>): number {
  const seen = new Set<string>();
  for (const id of ids) {
    let cur = doc.get(id);
    if (!cur) return doc.nodes.size; // deleted node falls back to full layout
    let root = id;
    while (cur.parentId) {
      const parent = doc.get(cur.parentId);
      if (parent && parent.type === 'frame' && parent.layout !== 'none') {
        root = parent.id;
        cur = parent;
      } else {
        break;
      }
    }
    for (const n of doc.walk(root)) seen.add(n.id);
  }
  return seen.size;
}

export function runLayout(doc: ArchaDocument, changedIds?: Iterable<string>): void {
  const ids = changedIds ? [...changedIds] : undefined;
  layoutCounter.calls++;
  if (ids) {
    layoutCounter.incrementalCalls++;
    layoutCounter.nodesVisited += countSubtree(doc, ids);
  } else {
    layoutCounter.fullCalls++;
    layoutCounter.nodesVisited += doc.nodes.size;
  }
  const t0 = performance.now();
  realRunLayout(doc, ids);
  layoutCounter.totalMs += performance.now() - t0;
}
