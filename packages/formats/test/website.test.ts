import { describe, expect, it } from 'vitest';
import { ArchaDocument, DocumentSession, insertOpsFor } from '@archa/core';
import { exportWebsite, pageBaseName, websitePages } from '../src';

/* Export → Website (blueprint RENDERING/06): pages, breakpoints, one stylesheet, pictures listed for main. */

function site(frames: Array<{ name: string; width: number; height?: number; text?: string; href?: string }>) {
  const s = new DocumentSession(ArchaDocument.create('Axen'));
  const root = s.doc.pages[0]!.rootId;
  const ids: string[] = [];
  for (const f of frames) {
    const { ops, rootId } = insertOpsFor({ type: 'frame', name: f.name, width: f.width, height: f.height ?? 800, fill: '#fafafa', children: [
      { type: 'text', name: 'Title', text: f.text ?? f.name, fontFamily: 'Geist', fontWeight: 600, fill: '#0a0a0a', ...(f.href ? { meta: { href: f.href } } : {}) },
      { type: 'image', name: 'Photo', x: 0, y: 100, width: 400, height: 300, src: 'asset:images/photo.jpg' },
      { type: 'polygon', name: 'Star', sides: 5, x: 500, y: 100, width: 40, height: 40, fill: '#ff5721' },
    ] } as never, root);
    s.apply({ author: { kind: 'user', id: 'u' }, label: 'x', baseRevision: s.revision, ops });
    ids.push(rootId);
  }
  return { doc: s.doc, ids };
}

describe('website pages', () => {
  it('strips breakpoint words from a frame name', () => {
    expect(pageBaseName('Home')).toBe('home');
    expect(pageBaseName('Home Mobile')).toBe('home');
    expect(pageBaseName('Home — Desktop 1440')).toBe('home');
    expect(pageBaseName('Pricing @768')).toBe('pricing');
    expect(pageBaseName('About (tablet)')).toBe('about');
  });

  it('joins frames of one page into breakpoints and names the first page index.html', () => {
    const { doc, ids } = site([{ name: 'Home', width: 1440 }, { name: 'Home Mobile', width: 390 }, { name: 'Pricing', width: 1440 }, { name: 'Home Tablet', width: 768 }]);
    const pages = websitePages(doc, ids);
    expect(pages.map((p) => p.file)).toEqual(['index.html', 'pricing.html']);
    const home = pages[0]!.variants.map((v) => [v.width, v.minWidth, v.maxWidth]);
    // widest first; each shows between the midpoints of its neighbours
    expect(home).toEqual([[1440, 1104, null], [768, 579, 1103], [390, 0, 578]]);
  });
});

describe('exportWebsite', () => {
  it('writes pages, one stylesheet with media queries, and lists pictures and fonts', () => {
    const { doc, ids } = site([{ name: 'Home', width: 1440 }, { name: 'Home Mobile', width: 390 }, { name: 'Work', width: 1440, href: 'https://axen.software' }]);
    const r = exportWebsite(doc, ids, { siteName: 'Axen', assetPath: (src) => (src.startsWith('asset:') ? `assets/images/${src.split('/').pop()}` : null) });
    expect(r.files.map((f) => f.path)).toEqual(['styles.css', 'index.html', 'work.html']);
    const css = String(r.files[0]!.data);
    const index = String(r.files[1]!.data);
    const work = String(r.files[2]!.data);
    // Both variants are in index.html; media queries pick one.
    expect(index.match(/data-archa-width="(\d+)"/g)).toEqual(['data-archa-width="1440"', 'data-archa-width="390"']);
    expect(css).toMatch(/@media \(min-width: 915px\)/);
    expect(css).toMatch(/@media \(max-width: 914px\)/);
    // Shared stylesheet, local font stylesheet, page background from the frame fill, zoom-to-fit script.
    expect(index).toContain('<link rel="stylesheet" href="styles.css">');
    expect(index).toContain('<link rel="stylesheet" href="assets/fonts.css">');
    expect(index).toContain('body { background: #fafafa; }');
    expect(index).toContain('addEventListener(\'resize\', fit)');
    expect(work).toContain('<title>Work · Axen</title>');
    // Non-HTML shapes become inline SVG; pictures point into assets/.
    expect(index).toContain('<svg');
    expect(index).toContain('src="assets/images/photo.jpg"');
    expect(r.assets).toEqual([{ src: 'asset:images/photo.jpg', path: 'assets/images/photo.jpg', maxWidth: 400, maxHeight: 300 }]);
    expect(r.fonts).toEqual([{ family: 'Geist', weights: [600] }]);
    expect(r.googleCss).toContain('family=Geist:wght@600');
    // A layer with a link exports as <a href>.
    expect(work).toContain('href="https://axen.software"');
  });

  it('class names stay unique across pages', () => {
    const { doc, ids } = site([{ name: 'Home', width: 1440 }, { name: 'About', width: 1440 }]);
    const r = exportWebsite(doc, ids, { siteName: 'Axen', assetPath: () => null });
    const css = String(r.files[0]!.data);
    expect(css).toContain('.title {');
    expect(css).toContain('.title-2 {');
  });
});
