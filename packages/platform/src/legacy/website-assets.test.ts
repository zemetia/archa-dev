import { ArchaDocument } from '@archa/core';
import { exportWebsite } from '@archa/formats';
import type { DocumentData } from '@archa/schema';
import { describe, expect, it } from 'vitest';
import { createAssetPather } from './website-assets';

const PNG = 'data:image/png;base64,iVBORw0KGgo=';

const base = {
  visible: true,
  locked: false,
  opacity: 1,
  rotation: 0,
  sizing: { horizontal: 'fixed', vertical: 'fixed' },
  fills: [],
  strokes: [],
  effects: [],
};

function makeDoc(): ArchaDocument {
  const data = {
    meta: { id: 'd1', name: 'Shop', createdAt: 0, updatedAt: 0, version: 1 },
    pages: ['page-1'],
    nodes: {
      'page-1': { ...base, id: 'page-1', type: 'page', name: 'Page 1', parentId: null, children: ['f1'], x: 0, y: 0, width: 1000, height: 1000 },
      f1: { ...base, id: 'f1', type: 'frame', name: 'Home', parentId: 'page-1', children: ['i1', 'i2'], x: 0, y: 0, width: 800, height: 600, layout: 'none', wrap: 0, fills: [{ type: 'solid', color: { l: 0.9, c: 0, h: 0, a: 1 }, opacity: 1, visible: true }] },
      i1: { ...base, id: 'i1', type: 'image', name: 'Hero', parentId: 'f1', src: PNG, fit: 'cover', x: 0, y: 0, width: 400, height: 300 },
      i2: { ...base, id: 'i2', type: 'image', name: 'Logo', parentId: 'f1', src: 'asset:images/abc123.jpg', fit: 'cover', x: 420, y: 0, width: 100, height: 100 },
    },
    variables: [],
    comments: [],
  } as unknown as DocumentData;
  return new ArchaDocument(data, 1);
}

describe('website assets', () => {
  it('gives each picture a relative path inside assets/images, stable per source', () => {
    const path = createAssetPather();
    const a = path(PNG);
    const b = path('asset:images/abc123.jpg');
    expect(a).toBe('assets/images/image-1.png');
    expect(b).toBe('assets/images/abc123.jpg');
    expect(path(PNG)).toBe(a);
    expect(path('asset:other/abc123.jpg')).toBe('assets/images/abc123-2.jpg');
    expect(path('https://cdn.example.com/p/cat.webp?x=1')).toMatch(/^assets\/images\/remote-\d+\.webp$/);
    expect(path('C:\\Users\\me\\a.png')).toBeNull();
  });

  it('exports a self-contained site: relative links, no data URLs or machine paths', () => {
    const site = exportWebsite(makeDoc(), ['f1'], { siteName: 'Shop', assetPath: createAssetPather() });
    const html = String(site.files.find((f) => f.path === 'index.html')?.data);
    const css = String(site.files.find((f) => f.path === 'styles.css')?.data);
    expect(html).toContain('<link rel="stylesheet" href="styles.css">');
    expect(site.assets.map((a) => a.path).sort()).toEqual(['assets/images/abc123.jpg', 'assets/images/image-1.png']);
    for (const text of [html, css]) {
      expect(text).not.toContain('data:image');
      expect(text).not.toMatch(/[A-Za-z]:\\|file:\/\//);
    }
    expect(`${html}${css}`).toContain('assets/images/image-1.png');
    expect(site.assets.find((a) => a.path.endsWith('image-1.png'))).toMatchObject({ src: PNG, maxWidth: 400, maxHeight: 300 });
  });
});
