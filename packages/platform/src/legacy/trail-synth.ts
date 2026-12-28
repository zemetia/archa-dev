import type { ArchaDocument } from '@archa/core';
import type { TrailAction, TrailStep } from '@archa/protocol';
import type { Op } from '@archa/schema';

const MAX_TRAIL_STEPS = 24;
const DEFAULT_START_BOUNDS = { x: 240, y: 180, width: 140, height: 80 };

/** Initial trail step when an agent run begins so its labeled cursor appears immediately. */
export function startTrailStep(label = 'Thinking', bounds = DEFAULT_START_BOUNDS): TrailStep {
  return {
    nodeId: '__start__',
    action: 'focus',
    name: label,
    bounds,
  };
}

function actionForOp(op: Op): TrailAction | null {
  switch (op.op) {
    case 'insert':
      return 'create';
    case 'update':
      return 'edit';
    case 'move':
      return 'move';
    case 'delete':
      return 'delete';
    default:
      return null;
  }
}

function nodeIdForOp(op: Op): string | null {
  if (op.op === 'insert') return op.node.id;
  if ('id' in op && typeof op.id === 'string') return op.id;
  return null;
}

/**
 * Computes canvas `TrailStep[]` from applied document ops so active agent cursors visibly travel
 * to every layer they create, edit, move, or delete.
 */
export function trailStepsFromOps(
  doc: ArchaDocument,
  ops: readonly Op[],
  snapshotBounds?: ReadonlyMap<string, { x: number; y: number; width: number; height: number; name: string }>,
): TrailStep[] {
  const steps: TrailStep[] = [];
  for (const op of ops) {
    const action = actionForOp(op);
    if (!action) continue;
    const id = nodeIdForOp(op);
    if (!id) continue;

    if (action === 'delete') {
      const before = snapshotBounds?.get(id);
      if (before) {
        steps.push({ action, nodeId: id, name: before.name, bounds: { x: before.x, y: before.y, width: before.width, height: before.height } });
      }
      continue;
    }

    const node = doc.get(id);
    if (!node) continue;
    let bounds: { x: number; y: number; width: number; height: number };
    try {
      bounds = doc.worldBounds(id);
    } catch {
      bounds = { x: node.x, y: node.y, width: node.width, height: node.height };
    }
    if (bounds.width <= 0 && bounds.height <= 0) continue;
    steps.push({
      action,
      nodeId: id,
      name: node.name || node.type,
      bounds,
    });
    if (steps.length >= MAX_TRAIL_STEPS) break;
  }
  return steps;
}

type Rect = { x: number; y: number; width: number; height: number };
const nodeBounds = (doc: ArchaDocument, id: string): Rect | null => {
  const node = doc.get(id);
  if (!node) return null;
  try {
    return doc.worldBounds(id);
  } catch {
    return { x: node.x, y: node.y, width: node.width, height: node.height };
  }
};
/** A node's own content: `children` is left out so adding a child does not look like editing its parent. */
const fingerprint = (node: object): string => {
  const { children: _children, ...own } = node as { children?: unknown };
  return JSON.stringify(own);
};

/**
 * Trail steps for a change we only learned about as "the document changed" (no ops): compares the
 * document before and after, so the cursor still travels to what was created, edited or deleted.
 */
export function trailStepsFromDiff(before: ArchaDocument, after: ArchaDocument): TrailStep[] {
  const steps: TrailStep[] = [];
  const add = (action: TrailAction, nodeId: string, name: string, bounds: Rect | null) => {
    if (bounds && (bounds.width > 0 || bounds.height > 0)) steps.push({ action, nodeId, name, bounds });
  };
  for (const [id, node] of after.nodes) {
    if (node.type === 'page') continue;
    const old = before.get(id);
    if (!old) add('create', id, node.name || node.type, nodeBounds(after, id));
    else if (fingerprint(old) !== fingerprint(node)) add('edit', id, node.name || node.type, nodeBounds(after, id));
    if (steps.length >= MAX_TRAIL_STEPS) return steps;
  }
  for (const [id, node] of before.nodes) {
    if (node.type === 'page' || after.get(id)) continue;
    add('delete', id, node.name || node.type, nodeBounds(before, id));
    if (steps.length >= MAX_TRAIL_STEPS) break;
  }
  return steps;
}
