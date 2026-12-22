import type { Document } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import {
  DEFAULT_SLIDE_SIZE,
  duplicateSlideOps,
  firstFillHex,
  isSafeEmbedUrl,
  moveSlideOps,
  newSlideOps,
  normalizeEmbedUrl,
  parseSize,
  placeSlide,
  resizeSlideOps,
  sizeLabel,
  slideFrames,
} from './slidesModel';

function makeDoc(): Document {
  return {
    version: 1,
    meta: {
      id: 'doc_1',
      name: 'Deck',
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-01-01T00:00:00Z',
    },
    pages: [{ id: 'p1', name: 'Page 1', rootId: 'root' }],
    nodes: {
      root: {
        id: 'root',
        type: 'page',
        name: 'Page 1',
        parentId: null,
        x: 0,
        y: 0,
        width: 0,
        height: 0,
        rotation: 0,
        opacity: 1,
        visible: true,
        locked: false,
        children: ['s1', 's2'],
      },
      s1: {
        id: 's1',
        type: 'frame',
        name: 'Slide 1',
        parentId: 'root',
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
        rotation: 0,
        opacity: 1,
        visible: true,
        locked: false,
        children: ['t1'],
        fills: [{ type: 'solid', color: '#ffffff', visible: true }],
        clip: true,
      },
      s2: {
        id: 's2',
        type: 'frame',
        name: 'Slide 2',
        parentId: 'root',
        x: 2000,
        y: 0,
        width: 1920,
        height: 1080,
        rotation: 0,
        opacity: 1,
        visible: true,
        locked: false,
        children: [],
        fills: [{ type: 'solid', color: '#111827', visible: true }],
        clip: true,
      },
      t1: {
        id: 't1',
        type: 'text',
        name: 'Heading',
        parentId: 's1',
        x: 100,
        y: 100,
        width: 600,
        height: 120,
        rotation: 0,
        opacity: 1,
        visible: true,
        locked: false,
        text: 'Hello slides',
        fontSize: 72,
      },
    },
    variables: {},
    comments: [],
  } as unknown as Document;
}

describe('slidesModel', () => {
  it('lists visible top-level frames in order', () => {
    const doc = makeDoc();
    expect(slideFrames(doc, 'root').map((n) => n.id)).toEqual(['s1', 's2']);
  });

  it('parses custom sizes and formats labels', () => {
    expect(parseSize('1920', '1080')).toEqual({ width: 1920, height: 1080 });
    expect(parseSize('0', '1080')).toBeNull();
    expect(parseSize('99999', '1080')).toBeNull();
    expect(sizeLabel(DEFAULT_SLIDE_SIZE)).toBe('Presentation 16:9');
    expect(sizeLabel({ width: 1234, height: 567 })).toBe('Custom 1234×567');
  });

  it('creates a new slide placed beside the previous one without overlapping', () => {
    const doc = makeDoc();
    const res = newSlideOps(doc, 'root', 2, { width: 1920, height: 1080 });
    expect(res.name).toBe('Slide 3');
    expect(res.ops).toHaveLength(1);
    const op = res.ops[0];
    expect(op?.op).toBe('insert');
    if (op?.op === 'insert') {
      expect(op.index).toBe(2);
      expect(op.node.x).toBeGreaterThan(2000 + 1920);
    }
    expect(placeSlide([], undefined, DEFAULT_SLIDE_SIZE)).toEqual({ x: 0, y: 0 });
  });

  it('reorders slides with one move op', () => {
    const doc = makeDoc();
    expect(moveSlideOps(doc, 'root', 's1', 0)).toEqual([]);
    expect(moveSlideOps(doc, 'root', 's2', 0)).toEqual([
      { op: 'move', id: 's2', parentId: 'root', index: 0 },
    ]);
  });

  it('duplicates a slide subtree with fresh ids', () => {
    const doc = makeDoc();
    const res = duplicateSlideOps(doc, 'root', 's1');
    expect(res).not.toBeNull();
    expect(res?.ops).toHaveLength(2);
    expect(res?.ops[0]?.op).toBe('insert');
    expect(res?.ops[1]?.op).toBe('insert');
    if (res?.ops[0]?.op === 'insert' && res.ops[1]?.op === 'insert') {
      expect(res.ops[0].node.id).not.toBe('s1');
      expect(res.ops[0].node.name).toBe('Slide 1 copy');
      expect(res.ops[1].parentId).toBe(res.ops[0].node.id);
    }
  });

  it('builds resize ops only when dimensions change', () => {
    const s1 = slideFrames(makeDoc(), 'root')[0];
    expect(s1).toBeDefined();
    if (!s1) return;
    expect(resizeSlideOps(s1, { width: 1920, height: 1080 })).toEqual([]);
    expect(resizeSlideOps(s1, { width: 1080, height: 1080 })).toHaveLength(1);
  });

  it('normalizes embed URLs, blocks unsafe schemes/tauri origin, and resolves fills', () => {
    expect(normalizeEmbedUrl('localhost:3000')).toBe('http://localhost:3000');
    expect(normalizeEmbedUrl('example.com')).toBe('https://example.com');
    expect(normalizeEmbedUrl('https://archa.dev')).toBe('https://archa.dev');
    expect(normalizeEmbedUrl('   ')).toBe('');
    for (const bad of [
      'javascript:alert(1)',
      'JaVaScRiPt:alert(1)',
      'tauri://localhost',
      'http://tauri.localhost/index.html',
      'https://tauri.localhost/',
      'http://tauri.localhost./index.html',
      'https://tauri.localhost.',
      'http:\\tauri.localhost',
      'http:\ttauri.localhost',
      'http://169.254.169.254/latest/meta-data/',
      'http://2852039166/',
      'http://0xA9FEA9FE/',
      'http://0251.0376.0251.0376/',
      'http://[::ffff:a9fe:a9fe]/',
      'http://[::ffff:169.254.169.254]/',
      'http://[::a9fe:a9fe]/',
      'http://[::169.254.169.254]/',
      'http://[64:ff9b::a9fe:a9fe]/',
      'http://[64:ff9b::169.254.169.254]/',
      'http://[64:ff9b:1::a9fe:a9fe]/',
      'http://[::ffff:0:a9fe:a9fe]/',
      'http://[2002:a9fe:a9fe::]/',
      'http://[2001:0:a9fe:a9fe::]/',
      'http://[2001:0::5601:5601]/',
      'file:///C:/Windows/System32',
      'C:\\Windows\\System32',
      'data:text/html,<script>alert(1)</script>',
      'chrome://settings',
      'edge://settings',
      'about:blank',
    ]) {
      expect(normalizeEmbedUrl(bad)).toBe('');
      expect(isSafeEmbedUrl(bad)).toBe(false);
    }
    expect(isSafeEmbedUrl('https://example.com')).toBe(true);
    expect(isSafeEmbedUrl('http://localhost:3000')).toBe(true);
    expect(isSafeEmbedUrl('http://[64:ff9b::93.184.216.34]/')).toBe(true);
    expect(isSafeEmbedUrl('http://[::1]:3000/')).toBe(true);
    const [, s2] = slideFrames(makeDoc(), 'root');
    expect(s2).toBeDefined();
    if (!s2) return;
    expect(firstFillHex(s2)).toBe('#111827');
  });
});
