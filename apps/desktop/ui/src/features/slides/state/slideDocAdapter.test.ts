import type { Document } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import {
  computeSlideScale,
  findSlideNodeAt,
  nodeBoundsInSlide,
  toArchaDocument,
} from './slideDocAdapter';

function makeRichDoc(): Document {
  return {
    version: 1,
    meta: {
      id: 'doc_rich',
      name: 'Rich Deck',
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
        children: ['s1'],
      },
      s1: {
        id: 's1',
        type: 'frame',
        name: 'Slide 1',
        parentId: 'root',
        x: 200,
        y: 100,
        width: 1920,
        height: 1080,
        fills: ['#ffffff'],
        clip: true,
        children: ['card', 't_hidden', 'emb'],
      },
      card: {
        id: 'card',
        type: 'frame',
        name: 'Card',
        parentId: 's1',
        x: 100,
        y: 120,
        width: 600,
        height: 400,
        cornerRadius: 16,
        fills: [{ type: 'solid', color: '#f3f4f6', visible: true }],
        children: ['title'],
      },
      title: {
        id: 'title',
        type: 'text',
        name: 'Title',
        parentId: 'card',
        x: 40,
        y: 30,
        width: 400,
        height: 80,
        text: 'Nested heading',
        fontSize: 48,
        fills: ['#111827'],
      },
      t_hidden: {
        id: 't_hidden',
        type: 'rect',
        name: 'Hidden Box',
        parentId: 's1',
        x: 100,
        y: 120,
        width: 600,
        height: 400,
        visible: false,
      },
      emb: {
        id: 'emb',
        type: 'embed',
        name: 'Site',
        parentId: 's1',
        x: 900,
        y: 120,
        width: 800,
        height: 600,
        url: 'https://example.com',
      },
    },
    variables: [],
    comments: [],
  } as unknown as Document;
}

describe('slideDocAdapter', () => {
  it('converts Tauri Document JSON into ArchaDocument with normalized defaults', () => {
    const doc = toArchaDocument(makeRichDoc(), 3);
    expect(doc).not.toBeNull();
    expect(doc?.revision).toBe(3);
    const s1 = doc?.get('s1');
    expect(s1?.type).toBe('frame');
    expect(s1?.rotation).toBe(0);
    expect(s1?.opacity).toBe(1);
    const title = doc?.get('title');
    expect(title?.type).toBe('text');
    if (title?.type === 'text') {
      expect(title.text).toBe('Nested heading');
      expect(title.spans).toEqual([]);
      expect(title.fills[0]?.type).toBe('solid');
      expect(title.fills[0]?.visible).toBe(true);
    }
  });

  it('computes nested node bounds relative to the owning slide', () => {
    const doc = toArchaDocument(makeRichDoc());
    expect(doc).not.toBeNull();
    if (!doc) return;
    expect(nodeBoundsInSlide(doc, 's1', 'title')).toEqual({
      x: 140,
      y: 150,
      width: 400,
      height: 80,
    });
  });

  it('hit-tests deepest visible unlocked child in reverse paint order', () => {
    const doc = toArchaDocument(makeRichDoc());
    expect(doc).not.toBeNull();
    if (!doc) return;
    // Inside nested title (100+40..100+440, 120+30..120+110); hidden box on top is skipped.
    expect(findSlideNodeAt(doc, 's1', 160, 170)?.id).toBe('title');
    // Inside card but outside title.
    expect(findSlideNodeAt(doc, 's1', 120, 130)?.id).toBe('card');
    // Inside embed.
    expect(findSlideNodeAt(doc, 's1', 1000, 200)?.id).toBe('emb');
    // Empty background.
    expect(findSlideNodeAt(doc, 's1', 1800, 900)).toBeNull();
  });

  it('clamps slide scale into bounds', () => {
    expect(computeSlideScale(1920, 1080, 960, 540)).toBeCloseTo(0.5);
    expect(computeSlideScale(1920, 1080, 10, 10)).toBe(0.05);
    expect(computeSlideScale(100, 100, 2000, 2000)).toBe(2);
  });
});
