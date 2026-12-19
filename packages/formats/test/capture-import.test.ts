import { describe, expect, it } from 'vitest';
import { captureToNodes, matchFontFamily, type CaptureBox, type CaptureNode } from '../src';

/* Captured web page → canvas layers (blueprint BROWSER/05 → Import). */

const box = (o: Partial<CaptureBox> & { x: number; y: number; w: number; h: number; children?: CaptureNode[] }): CaptureBox => ({
  k: 'box', tag: 'div', fills: [], strokes: [], sides: {}, effects: [], radius: 0, opacity: 1, clip: false, children: [], ...o,
});

const page = box({
  x: 0, y: 0, w: 1440, h: 2000, tag: 'body', fills: [{ type: 'solid', color: '#ffffff' }],
  children: [
    // A wrapper that paints nothing: its children are lifted into the page.
    box({ x: 0, y: 0, w: 1440, h: 120, children: [
      { k: 'text', x: 180, y: 40, w: 300, h: 40, text: 'Find your accent', font: 'geistSans', size: 32, weight: 600, lh: 1.25, ls: -0.5, color: '#0a0a0a', align: 'left', lines: 1, spans: [{ start: 10, end: 16, color: '#ff5721' }] },
    ] }),
    // A card: fills, border, radius, shadow; one-sided border becomes a rectangle.
    box({ x: 180, y: 300, w: 400, h: 200, tag: 'section', id: 'services', fills: [{ type: 'solid', color: '#fafafa' }], strokes: [{ color: '#ebebeb', width: 1 }], radius: 12,
      effects: [{ type: 'drop-shadow', x: 0, y: 4, blur: 12, color: '#0000001a' }], sides: {},
      children: [
        { k: 'img', x: 200, y: 320, w: 100, h: 80, src: 'https://site/a.png', fit: 'crop', radius: 8, opacity: 1, alt: 'Team photo' },
        { k: 'svg', x: 320, y: 320, w: 24, h: 24, svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M2 2h20v20H2z" fill="#ff5721"/></svg>', opacity: 1 },
        box({ x: 200, y: 450, w: 360, h: 1, sides: { top: { width: 1, color: '#e5e5e5' } } }),
      ] }),
    { k: 'text', x: 180, y: 1500, w: 600, h: 60, text: 'Far below', font: 'Inter', size: 16, weight: 400, lh: 1.5, ls: 0, color: '#525252', align: 'left', lines: 2, spans: [] },
  ],
});

type N = { type: string; name: string; x: number; y: number; width: number; height: number; children?: N[]; [k: string]: unknown };

describe('captureToNodes', () => {
  it('turns boxes, text, pictures and svg into placed layers, flattening empty wrappers', () => {
    const r = captureToNodes(page, { name: 'Axen', width: 1440, background: '#ffffff', fontFor: (f) => matchFontFamily(f, ['Inter', 'Geist', 'Geist Mono']), imageFor: (u) => (u === 'https://site/a.png' ? 'C:/cap/assets/a.png' : null) });
    const root = r.node as unknown as N;
    expect(root).toMatchObject({ type: 'frame', name: 'Axen', width: 1440, height: 2000, clip: true });
    const [title, card, below] = root.children!;
    expect(title).toMatchObject({ type: 'text', x: 180, y: 40, text: 'Find your accent', fontFamily: 'Geist', fontSize: 32, fontWeight: 600, lineHeight: 1.25, letterSpacing: -0.5, textSizing: 'auto-width' });
    expect((title as N).spans).toEqual([{ start: 10, end: 16, fills: [{ type: 'solid', color: '#ff5721' }] }]);
    expect(card).toMatchObject({ type: 'frame', name: 'services', x: 180, y: 300, cornerRadius: 12, strokes: [{ color: '#ebebeb', width: 1, align: 'inside' }] });
    const [img, svg, rule] = card!.children!;
    expect(img).toMatchObject({ type: 'image', name: 'Team photo', x: 20, y: 20, src: 'C:/cap/assets/a.png', cornerRadius: 8 });
    expect(svg).toMatchObject({ x: 140, y: 20 });
    expect(rule!.children![0]).toMatchObject({ type: 'rect', name: 'Border top', height: 1 });
    expect(below).toMatchObject({ type: 'text', textSizing: 'auto-height', width: 636 }); // 6% slack so the browser's lines never wrap again
    expect(r.counts).toMatchObject({ texts: 2, images: 1, vectors: 1 });
  });

  it('imports one band of the page (a section), relative to its top', () => {
    const r = captureToNodes(page, { name: 'Services', width: 1440, range: { y0: 280, y1: 560 } });
    const root = r.node as unknown as N;
    expect(root.height).toBe(280);
    expect(root.children!.map((c) => c.name)).toEqual(['services']);
    expect(root.children![0]!.y).toBe(20);
    // without imageFor a picture keeps its page URL
    expect(root.children![0]!.children![0]).toMatchObject({ type: 'image', src: 'https://site/a.png' });
    expect(r.dropped).toBe(0);
  });
});

describe('matchFontFamily', () => {
  const known = ['Inter', 'Inter Tight', 'Geist', 'Geist Mono', 'DM Sans'];
  it('maps next/font and variable names onto bundled families', () => {
    expect(matchFontFamily('geistSans', known)).toBe('Geist');
    expect(matchFontFamily('geistMono', known)).toBe('Geist Mono');
    expect(matchFontFamily('__Inter_a1b2c3', known)).toBe('Inter');
    expect(matchFontFamily('Inter Variable', known)).toBe('Inter');
    expect(matchFontFamily('DM Sans', known)).toBe('DM Sans');
    expect(matchFontFamily('Helvetica Neue', known)).toBe('Helvetica Neue');
  });
});
