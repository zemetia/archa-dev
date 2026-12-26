import { ArchaDocument } from '@archa/core';
import type { DocumentData, Op } from '@archa/schema';
import { describe, expect, it } from 'vitest';
import { startTrailStep, trailStepsFromOps } from './trail-synth';

function makeDoc(): ArchaDocument {
  const data = {
    meta: { id: 'd1', name: 'Test', createdAt: 0, updatedAt: 0, version: 1 },
    pages: ['page-1'],
    nodes: {
      'page-1': { id: 'page-1', type: 'page', name: 'Page 1', parentId: null, children: ['n1'], visible: true, locked: false, opacity: 1, x: 0, y: 0, width: 1000, height: 1000, rotation: 0, sizing: { horizontal: 'fixed', vertical: 'fixed' }, fills: [], strokes: [], effects: [] },
      n1: { id: 'n1', type: 'rect', name: 'Hero Card', parentId: 'page-1', visible: true, locked: false, opacity: 1, x: 100, y: 80, width: 320, height: 160, rotation: 0, sizing: { horizontal: 'fixed', vertical: 'fixed' }, fills: [], strokes: [], effects: [] },
    },
    variables: [],
    comments: [],
  } as unknown as DocumentData;
  return new ArchaDocument(data, 1);
}

describe('trail-synth', () => {
  it('creates an initial focus step for a running agent', () => {
    const step = startTrailStep('claude');
    expect(step.action).toBe('focus');
    expect(step.name).toBe('claude');
    expect(step.bounds.width).toBeGreaterThan(0);
  });

  it('produces trail steps from edit and delete ops', () => {
    const doc = makeDoc();
    const snap = new Map([['gone', { x: 10, y: 20, width: 50, height: 40, name: 'Old Box' }]]);
    const ops: Op[] = [
      { op: 'update', id: 'n1', patch: { name: 'Hero Card' } },
      { op: 'delete', id: 'gone' },
    ];
    const steps = trailStepsFromOps(doc, ops, snap);
    expect(steps).toHaveLength(2);
    expect(steps[0]).toMatchObject({ action: 'edit', nodeId: 'n1', name: 'Hero Card' });
    expect(steps[1]).toMatchObject({ action: 'delete', nodeId: 'gone', name: 'Old Box' });
  });
});
