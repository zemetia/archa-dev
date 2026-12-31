import { ArchaDocument, applyOps, insertOpsFor } from '@archa/core';
import { exportHtml, exportHtmlStandalone } from '@archa/formats';
import { describe, expect, it } from 'vitest';

function docWith(text: Record<string, unknown>) {
  const doc = ArchaDocument.create('Curves');
  const root = doc.toData().pages[0]?.rootId ?? '';
  const frame = insertOpsFor({ type: 'frame', name: 'Board', x: 0, y: 0, width: 520, height: 340, layout: 'none' }, root);
  applyOps(doc, frame.ops);
  const t = insertOpsFor({ type: 'text', name: 'Headline', x: 40, y: 60, text: '• Spring Menu • Iced Matcha', fontSize: 28, fontWeight: 700, textSizing: 'auto-width', ...text }, frame.rootId);
  applyOps(doc, t.ops);
  return { doc, frame: frame.rootId, text: t.rootId };
}

const green = [{ type: 'solid', color: '#9be15d' }];
const brown = [{ type: 'solid', color: '#5a3a1a' }];

describe('curved text export (HTML)', () => {
  it('writes an arc as <svg><path><textPath>, one line, no underline', () => {
    const { doc, frame } = docWith({ curve: 60, fills: green, textEffect: { type: 'glow', transparency: 20, spread: 50 } });
    const html = exportHtmlStandalone(doc, frame);
    expect(html).toContain('<svg');
    expect(html).toMatch(/<path id="t-[\w-]+" d="M[\d.-]+ [\d.-]+ A[\d.]+ [\d.]+ 0 [01] 1 [\d.-]+ [\d.-]+" fill="none"\/>/);
    expect(html).toContain('<textPath href="#t-');
    expect(html).toContain('startOffset="50%"');
    expect(html).toContain('text-anchor="middle"');
    expect(html).toContain('• Spring Menu • Iced Matcha');
    expect(html).toContain('drop-shadow(');
    expect(html).not.toContain('text-decoration');
    expect(html).not.toContain('<p ');
  });

  it('keeps per-span colours as tspans', () => {
    const { doc, frame } = docWith({ curve: 60, fills: green, spans: [{ start: 2, end: 8, fills: brown }] });
    const html = exportHtmlStandalone(doc, frame);
    expect(html).toMatch(/<tspan fill="#5a3a1a(ff)?">Spring<\/tspan>/);
  });

  it('a sagging curve runs counter-clockwise; a big curve uses the large-arc flag', () => {
    const s = docWith({ curve: -50 });
    const sag = exportHtmlStandalone(s.doc, s.frame);
    expect(sag).toMatch(/A[\d.]+ [\d.]+ 0 0 0 /);
    const { doc, frame } = docWith({ curve: 100 });
    expect(exportHtmlStandalone(doc, frame)).toMatch(/A[\d.]+ [\d.]+ 0 1 1 /);
  });

  it('the arc path is as long as the text it carries (radius × angle)', () => {
    const { doc, frame } = docWith({ curve: 60 });
    const html = exportHtmlStandalone(doc, frame);
    const m = /d="M([\d.-]+) ([\d.-]+) A([\d.]+) [\d.]+ 0 [01] 1 ([\d.-]+) ([\d.-]+)"/.exec(html);
    const [x0, r, x1] = [Number(m?.[1]), Number(m?.[3]), Number(m?.[4])];
    const half = Math.asin((x1 - x0) / 2 / r);
    expect(r * 2 * half).toBeGreaterThan(100);
    expect(x0 + x1).toBeCloseTo(doc.require(doc.children(frame)[0]?.id ?? '').width, 0);
  });

  it('straight text stays a paragraph, tilted by rotation', () => {
    const { doc, frame } = docWith({ rotation: 12, fills: green });
    const [page, css] = exportHtml(doc, frame, { style: 'css', inlineAssets: true }).map((f) => String(f.data));
    expect(page).toContain('<p ');
    expect(page).not.toContain('<textPath');
    expect(css).toMatch(/rotate: 12deg/);
  });

  it('a grid frame packs its lines at the start instead of stretching them over the frame', () => {
    const { doc, frame } = docWith({});
    applyOps(doc, [{ op: 'update', id: frame, patch: { layout: 'row', wrap: 3, gap: 8 } }]);
    const css = exportHtml(doc, frame, { style: 'css', inlineAssets: true }).map((f) => String(f.data)).join(' ');
    expect(css).toMatch(/display: grid/);
    expect(css).toMatch(/align-content: start/);
  });
});
