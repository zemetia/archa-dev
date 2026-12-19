import { describe, expect, it } from 'vitest';
import { ArchaDocument, DocumentSession, insertOpsFor } from '@archa/core';
import { imageNodeSchema } from '@archa/schema';
import { exportHtmlStandalone, exportSvg } from '../src';

/* Picture crop / flip / adjustments and dashed borders (slide editor toolbars) reach every export. */

function slide(image: Record<string, unknown>, rect: Record<string, unknown> = {}) {
  const s = new DocumentSession(ArchaDocument.create('Deck'));
  const root = s.doc.pages[0]!.rootId;
  const { ops, rootId } = insertOpsFor({ type: 'frame', name: 'Slide', width: 800, height: 450, fill: '#ffffff', children: [
    { type: 'image', name: 'Photo', width: 200, height: 100, src: 'data:image/png;base64,iVBORw0KGgo=', ...image },
    { type: 'rect', name: 'Box', x: 300, width: 100, height: 100, fill: '#eeeeee', ...rect },
  ] } as never, root);
  s.apply({ author: { kind: 'user', id: 'u' }, label: 'x', baseRevision: 0, ops });
  return { doc: s.doc, id: rootId };
}

describe('image adjustments', () => {
  it('older documents parse with no crop, no flip and neutral filters', () => {
    const n = imageNodeSchema.parse({ id: 'i', name: 'Old', parentId: 'p', type: 'image', src: 'asset:images/a.png' });
    expect(n.crop).toBeNull();
    expect([n.flipX, n.flipY]).toEqual([false, false]);
    expect(n.filters).toEqual({ brightness: 1, contrast: 1, saturation: 1, grayscale: 0, blur: 0 });
  });

  it('HTML (website and PDF) crops with object-view-box, flips with scale and adjusts with filter', () => {
    const { doc, id } = slide({ flipX: true, crop: { x: 0.1, y: 0, width: 0.5, height: 1 }, filters: { brightness: 1.2, contrast: 1, saturation: 0, grayscale: 0, blur: 0 } });
    const html = exportHtmlStandalone(doc, id);
    expect(html).toContain('object-view-box: inset(0% 40% 0% 10%)');
    expect(html).toContain('scale: -1 1');
    expect(html).toMatch(/filter: brightness\(1\.2\) saturate\(0\)/);
  });

  it('SVG mirrors and filters the picture, and draws dashed borders', () => {
    const { doc, id } = slide({ flipY: true, filters: { brightness: 1, contrast: 1, saturation: 1, grayscale: 1, blur: 0 } },
      { strokes: [{ color: '#111111', width: 2, align: 'center', dash: 'dashed' }] });
    const svg = exportSvg(doc, id);
    expect(svg).toContain('scale(1 -1)');
    expect(svg).toContain('filter:grayscale(1)');
    expect(svg).toContain('stroke-dasharray="6 4"');
  });

  it('HTML draws a dashed border as an outline where the stroke sits', () => {
    const { doc, id } = slide({}, { strokes: [{ color: '#111111', width: 4, align: 'inside', dash: 'dotted' }] });
    const html = exportHtmlStandalone(doc, id);
    expect(html).toContain('outline: 4px dotted #111111');
    expect(html).toContain('outline-offset: -4px');
  });
});
