import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { ArchaDocument, DocumentSession, insertOpsFor } from '@archa/core';
import { pdfEstimate } from '../src/pdf-estimate';

/* PDF size-estimate input (blueprint RENDERING/05): images read from headers only, effects, hidden layers skipped. */

/** PNG signature + IHDR: enough for the header reader (width, height, colour type). */
function pngHeader(w: number, h: number, colorType: number): Buffer {
  const b = Buffer.alloc(33);
  b.writeUInt32BE(0x89504e47, 0); b.writeUInt32BE(0x0d0a1a0a, 4); b.writeUInt32BE(13, 8); b.write('IHDR', 12, 'latin1');
  b.writeUInt32BE(w, 16); b.writeUInt32BE(h, 20); b[24] = 8; b[25] = colorType;
  return b;
}

let dir = '';
afterEach(() => { if (dir) rmSync(dir, { recursive: true, force: true }); });

describe('pdfEstimate', () => {
  it('lists visible images with box, natural size, alpha and file size, plus blur area', () => {
    dir = mkdtempSync(join(tmpdir(), 'archa-est-'));
    mkdirSync(join(dir, 'images'));
    writeFileSync(join(dir, 'images', 'a.png'), pngHeader(4032, 3024, 6));
    const s = new DocumentSession(ArchaDocument.create('Est'));
    const { ops, rootId } = insertOpsFor({ type: 'frame', name: 'Page', width: 1440, height: 900, children: [
      { type: 'image', name: 'Photo', width: 400, height: 300, src: 'asset:images/a.png' },
      { type: 'image', name: 'Hidden', width: 400, height: 300, src: 'asset:images/a.png', visible: false },
      { type: 'image', name: 'Inline', width: 100, height: 50, fit: 'fit', src: `data:image/png;base64,${pngHeader(200, 100, 2).toString('base64')}` },
      { type: 'rect', name: 'Card', width: 100, height: 100, effects: [{ color: '#0000001a', x: 0, y: 4, blur: 10 }] },
      { type: 'ellipse', name: 'Glow', width: 100, height: 100, effects: [{ type: 'layer-blur', radius: 10 }] },
    ] } as never, s.doc.pages[0]!.rootId);
    s.apply({ author: { kind: 'user', id: 'u' }, label: 'x', baseRevision: 0, ops });
    const r = pdfEstimate(s.doc, [rootId], dir);
    expect(r.images).toHaveLength(2);
    expect(r.images[0]).toMatchObject({ key: 'asset:images/a.png', box: { w: 400, h: 300 }, natural: { w: 4032, h: 3024 }, fit: 'cover', mime: 'image/png', bytes: 33, alpha: true });
    expect(r.images[1]).toMatchObject({ natural: { w: 200, h: 100 }, fit: 'contain', alpha: false });
    expect(r.effectArea).toBe(120 * 120);
    expect(r.baseBytes).toBeGreaterThan(0);
  });
});
