/*
 * Builds the synthetic 6-page website used by pdf-bench (dev only — blueprint RENDERING/05): photos
 * (PNG, 3000×2000, as people paste them), a transparent cutout, text, vectors, drop shadows and blurs.
 * Images must already be in <out>-data/assets/images/ (photo0–5.png, cutout.png).
 *   node <bundled>.cjs <out.archa>
 */
import { writeFileSync } from 'node:fs';
import { ArchaDocument, DocumentSession, insertOpsFor } from '@archa/core';
import { encodeArcha } from '@archa/formats';

const s = new DocumentSession(ArchaDocument.create('Synthetic site'));
const root = s.doc.pages[0]!.rootId;
const shadow = { color: '#0000002e', x: 0, y: 12, blur: 32 };
for (let p = 0; p < 6; p++) {
  const cards = [0, 1, 2].map((i) => ({
    type: 'frame', name: `Card ${i}`, layout: 'column', gap: 12, padding: 20, cornerRadius: 16, fill: '#ffffff', width: 400, sizing: { horizontal: 'fixed', vertical: 'hug' }, effects: [shadow],
    children: [
      { type: 'image', name: 'Thumb', width: 360, height: 220, cornerRadius: 12, src: `asset:images/photo${(p + i) % 6}.png` },
      { type: 'text', name: 'Card title', text: `Warehouse type ${p * 3 + i + 1}`, fontSize: 22, fontWeight: 600, fill: '#111111' },
      { type: 'text', name: 'Card body', text: 'Ready stock, concrete roads, 24/7 security and a dedicated substation for every tenant.', fontSize: 14, fill: '#52525b', width: 360, textSizing: 'auto-height' },
      { type: 'polygon', name: 'Badge', sides: 6, width: 24, height: 24, fill: '#c8102e' },
    ],
  }));
  const { ops } = insertOpsFor({
    type: 'frame', name: `Page ${p + 1}`, x: p * 1600, y: 0, width: 1440, height: 2400, fill: '#f4f4f5', children: [
      { type: 'image', name: 'Hero', x: 0, y: 0, width: 1440, height: 800, src: `asset:images/photo${p}.png` },
      { type: 'rect', name: 'Glass', x: 80, y: 520, width: 640, height: 200, cornerRadius: 24, fill: '#ffffff40', effects: [{ type: 'background-blur', radius: 24 }] },
      { type: 'text', name: 'Headline', x: 120, y: 560, text: `Industrial park — page ${p + 1}`, fontSize: 56, fontWeight: 700, fill: '#ffffff' },
      { type: 'ellipse', name: 'Glow', x: 1000, y: 900, width: 300, height: 300, fill: '#c8102e', effects: [{ type: 'layer-blur', radius: 40 }] },
      { type: 'image', name: 'Cutout', x: 900, y: 1500, width: 480, height: 480, src: 'asset:images/cutout.png' },
      { type: 'frame', name: 'Cards', x: 80, y: 900, layout: 'row', gap: 24, sizing: { horizontal: 'hug', vertical: 'hug' }, children: cards },
      { type: 'text', name: 'Body', x: 80, y: 1500, width: 760, textSizing: 'auto-height', fontSize: 18, fill: '#27272a', text: 'Lorem ipsum dolor sit amet, consectetur adipiscing elit. '.repeat(12) },
      { type: 'path', name: 'Wave', x: 0, y: 2200, width: 1440, height: 200, d: 'M0 100 C 360 0 720 200 1080 100 S 1440 0 1440 100 L1440 200 L0 200 Z', viewBox: { x: 0, y: 0, width: 1440, height: 200 }, fill: '#18181b' },
    ],
  } as never, root);
  s.apply({ author: { kind: 'user', id: 'u' }, label: 'x', baseRevision: s.revision, ops });
}
writeFileSync(process.argv[2]!, encodeArcha(s.doc.toData()));
