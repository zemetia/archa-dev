import { ArchaDocument, applyOps, insertOpsFor } from '@archa/core';
import type { NodeInput } from '@archa/schema';

export const SLIDE_W = 1920;
export const SLIDE_H = 1080;
export const SLIDE_COUNT = 12;
const GAP = 160;

/** A 1920x1080 picture generated on the fly (data URL), so the fixture needs no files. */
function pictureUrl(seed: number): string {
  const c = document.createElement('canvas');
  c.width = 640;
  c.height = 360;
  const g = c.getContext('2d')!;
  const grad = g.createLinearGradient(0, 0, 640, 360);
  grad.addColorStop(0, `hsl(${(seed * 47) % 360} 70% 55%)`);
  grad.addColorStop(1, `hsl(${(seed * 47 + 120) % 360} 70% 35%)`);
  g.fillStyle = grad;
  g.fillRect(0, 0, 640, 360);
  for (let i = 0; i < 40; i++) {
    g.fillStyle = `rgba(255,255,255,${0.04 + (i % 5) * 0.02})`;
    g.beginPath();
    g.arc((i * 97 + seed * 31) % 640, (i * 53) % 360, 20 + (i % 7) * 8, 0, Math.PI * 2);
    g.fill();
  }
  return c.toDataURL('image/png');
}

/**
 * 12 slides, each: background, title + body text, a picture, a card with a drop shadow and a
 * layer-blurred accent, plus a frosted (background-blur) panel. Returns the document and the
 * ids the bench drags (`dragId` = slide 1's card, which holds text and a shadow).
 */
export function buildFixture(count = SLIDE_COUNT): {
  doc: ArchaDocument;
  dragId: string;
  slideIds: string[];
  resizeId: string;
} {
  const doc = ArchaDocument.create('Bench deck');
  const root = doc.pages[0]!.rootId;
  const slideIds: string[] = [];
  let dragId = '';
  let resizeId = '';
  const add = (input: Record<string, unknown>, parent: string): string => {
    const { ops, rootId } = insertOpsFor(input as unknown as NodeInput, parent);
    applyOps(doc, ops);
    return rootId;
  };
  for (let i = 0; i < count; i++) {
    const slide = add(
      {
        type: 'frame',
        name: `Slide ${i + 1}`,
        x: i * (SLIDE_W + GAP),
        y: 0,
        width: SLIDE_W,
        height: SLIDE_H,
        fills: [i % 2 ? '#0f172a' : '#f8fafc'],
        clip: true,
      },
      root,
    );
    slideIds.push(slide);
    const dark = i % 2 === 1;
    add(
      {
        type: 'text',
        name: 'Title',
        text: `Slide ${i + 1}: quarterly results`,
        x: 120,
        y: 90,
        width: 1100,
        fontSize: 88,
        fontWeight: 700,
        textSizing: 'auto-height',
        fills: [dark ? '#f8fafc' : '#0f172a'],
      },
      slide,
    );
    add(
      {
        type: 'text',
        name: 'Body',
        text: 'Revenue grew across every region while costs stayed flat. The next quarter focuses on retention, onboarding speed and a calmer, faster product.',
        x: 120,
        y: 250,
        width: 900,
        fontSize: 36,
        textSizing: 'auto-height',
        fills: [dark ? '#cbd5e1' : '#334155'],
      },
      slide,
    );
    add(
      {
        type: 'rect',
        name: 'Picture',
        x: 1120,
        y: 120,
        width: 640,
        height: 360,
        fills: [{ type: 'image', src: pictureUrl(i), fit: 'crop' }],
      },
      slide,
    );
    const card = add(
      {
        type: 'frame',
        name: 'Card',
        x: 120,
        y: 520,
        width: 760,
        height: 380,
        cornerRadius: 28,
        fills: ['#ffffff'],
        effects: [{ type: 'drop-shadow', color: '#00000066', x: 0, y: 24, blur: 48 }],
      },
      slide,
    );
    add(
      {
        type: 'text',
        name: 'Card text',
        text: 'Key metric',
        x: 40,
        y: 40,
        width: 600,
        fontSize: 56,
        fontWeight: 600,
        textSizing: 'auto-height',
        fills: ['#111111'],
      },
      card,
    );
    add(
      {
        type: 'ellipse',
        name: 'Accent',
        x: 1100,
        y: 560,
        width: 420,
        height: 420,
        fills: ['#6366f1'],
        effects: [{ type: 'layer-blur', radius: 32 }],
      },
      slide,
    );
    add(
      {
        type: 'rect',
        name: 'Glass',
        x: 980,
        y: 640,
        width: 780,
        height: 300,
        cornerRadius: 24,
        fills: ['#ffffff33'],
        effects: [
          { type: 'background-blur', radius: 24 },
          { type: 'drop-shadow', color: '#00000040', x: 0, y: 12, blur: 32 },
        ],
      },
      slide,
    );
    if (i === 0) {
      dragId = card;
      resizeId = card;
    }
  }
  doc.revision = 1;
  return { doc, dragId, slideIds, resizeId };
}
