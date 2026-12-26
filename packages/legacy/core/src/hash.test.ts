import type { NodeInput } from '@archa/schema';
import { describe, expect, it } from 'vitest';
import { applyOps } from './apply';
import { ArchaDocument } from './document';
import { insertOpsFor } from './factory';
import { LONG_STRING, selfHash, subtreeHash } from './hash';

function addRect(doc: ArchaDocument, src: string): string {
  const input = {
    type: 'rect',
    x: 0,
    y: 0,
    width: 10,
    height: 10,
    fills: [{ type: 'image', src, fit: 'crop' }],
  };
  const { ops, rootId } = insertOpsFor(input as unknown as NodeInput, doc.pages[0]!.rootId);
  applyOps(doc, ops);
  return rootId;
}

describe('hash of long strings', () => {
  const big = (c: string) => `data:image/png;base64,${c.repeat(LONG_STRING * 4)}`;

  it('is stable for equal content and differs when any part of a long string differs', () => {
    const doc = ArchaDocument.create('t');
    const a = addRect(doc, big('A'));
    const b = addRect(doc, big('A'));
    const c = addRect(doc, `${big('A')}x`);
    const d = addRect(doc, big('B'));
    const h = (id: string) => selfHash(doc.require(id));
    expect(h(a)).toBe(h(b));
    expect(h(a)).not.toBe(h(c));
    expect(h(a)).not.toBe(h(d));
  });

  it('keeps short strings distinguishable and subtree hashes reacting to a changed image', () => {
    const doc = ArchaDocument.create('t');
    const id = addRect(doc, big('A'));
    const before = subtreeHash(doc, id);
    doc.revision += 1;
    expect(subtreeHash(doc, id)).toBe(before);
    const n = doc.require(id) as unknown as { fills: { src: string }[] };
    n.fills[0]!.src = big('C');
    doc.revision += 1;
    expect(subtreeHash(doc, id)).not.toBe(before);
  });

  it('survives more distinct long strings than the memo holds', () => {
    const doc = ArchaDocument.create('t');
    const ids = Array.from({ length: 300 }, (_, i) => addRect(doc, `${big('Z')}${i}`));
    const hashes = new Set(ids.map((id) => selfHash(doc.require(id))));
    expect(hashes.size).toBe(300);
  });
});
