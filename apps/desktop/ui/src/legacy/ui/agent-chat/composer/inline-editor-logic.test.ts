import type { ChatImage } from '@archa/protocol';
import { describe, expect, it } from 'vitest';
import {
  findSlashQuery,
  formatComponentBadgeLabel,
  formatImageBadgeLabel,
  imagePreviews,
  samePreviews,
  isTokensEmpty,
  serializeComposerTokens,
  shouldReplaceAutoComponentBadge,
  type ComposerToken,
} from './inline-editor-logic';

const img = (n: number): ChatImage => ({
  mime: 'image/png',
  data: `img-${n}`,
  thumb: `thumb-${n}`,
});

describe('inline-editor-logic', () => {
  it('formats single and multi-select component badge labels', () => {
    expect(formatComponentBadgeLabel([])).toBe('');
    expect(formatComponentBadgeLabel(['Header'])).toBe('Header');
    expect(formatComponentBadgeLabel(['Komponen A', 'B', 'C', 'D'])).toBe('Komponen A +3 more');
  });

  it('formats image badge labels starting at 1', () => {
    expect(formatImageBadgeLabel(1)).toBe('[Image #1]');
    expect(formatImageBadgeLabel(2)).toBe('[Image #2]');
  });

  it('serializes text, images, and components in exact inline order', () => {
    const tokens: ComposerToken[] = [
      { kind: 'text', text: 'Compare ' },
      { kind: 'image', id: 'i1', image: img(1) },
      { kind: 'text', text: ' with ' },
      { kind: 'component', id: 'c1', nodeIds: ['n1', 'n2'], label: 'Hero +1 more' },
      { kind: 'text', text: ' and ' },
      { kind: 'image', id: 'i2', image: img(2) },
    ];
    const result = serializeComposerTokens(tokens);
    expect(result.prompt).toBe('Compare [Image #1] with [Hero +1 more] and [Image #2]');
    expect(result.images.map((i) => i.data)).toEqual(['img-1', 'img-2']);
    expect(result.focus).toEqual(['n1', 'n2']);
  });

  it('deduplicates focus node IDs across multiple component badges', () => {
    const result = serializeComposerTokens([
      { kind: 'component', id: 'c1', nodeIds: ['n1', 'n2'], label: 'A +1 more' },
      { kind: 'text', text: ' ' },
      { kind: 'component', id: 'c2', nodeIds: ['n2', 'n3'], label: 'B +1 more' },
    ]);
    expect(result.focus).toEqual(['n1', 'n2', 'n3']);
  });

  it('replaces auto component badge only before user edits or refocuses', () => {
    expect(shouldReplaceAutoComponentBadge(null, false)).toBe(false);
    expect(shouldReplaceAutoComponentBadge('c1', false)).toBe(true);
    expect(shouldReplaceAutoComponentBadge('c1', true)).toBe(false);
  });

  it('detects empty token lists accurately', () => {
    expect(isTokensEmpty([])).toBe(true);
    expect(isTokensEmpty([{ kind: 'text', text: '   ' }])).toBe(true);
    expect(isTokensEmpty([{ kind: 'image', id: 'i1', image: img(1) }])).toBe(false);
    expect(isTokensEmpty([{ kind: 'component', id: 'c1', nodeIds: ['n1'], label: 'Btn' }])).toBe(false);
  });

  it('finds slash queries before the caret', () => {
    expect(findSlashQuery('use /des')).toEqual({ start: 4, end: 8, query: 'des' });
    expect(findSlashQuery('/')).toEqual({ start: 0, end: 1, query: '' });
    expect(findSlashQuery('no slash here')).toBeNull();
  });

  it('lists one preview per image badge, numbered like the badges', () => {
    const tokens: ComposerToken[] = [
      { kind: 'text', text: 'see ' },
      { kind: 'image', id: 'a', image: img(1) },
      { kind: 'component', id: 'c', nodeIds: ['n'], label: 'Button' },
      { kind: 'image', id: 'b', image: img(2) },
    ];
    const previews = imagePreviews(tokens);
    expect(previews.map((p) => [p.id, p.n, p.thumb])).toEqual([
      ['a', 1, 'thumb-1'],
      ['b', 2, 'thumb-2'],
    ]);
    expect(previews[1]?.full).toBe('data:image/png;base64,img-2');
    // Removing the first badge renumbers the rest, like the badge labels.
    expect(
      imagePreviews(tokens.filter((t) => !(t.kind === 'image' && t.id === 'a'))).map((p) => p.n),
    ).toEqual([1]);
  });

  it('detects unchanged previews', () => {
    const a = imagePreviews([{ kind: 'image', id: 'a', image: img(1) }]);
    expect(samePreviews(a, imagePreviews([{ kind: 'image', id: 'a', image: img(1) }]))).toBe(true);
    expect(samePreviews(a, [])).toBe(false);
  });

  it('expands glossary badges on send and treats them as non-empty', () => {
    const glossaryToken: ComposerToken = {
      kind: 'glossary',
      id: 'g1',
      label: 'B-Tree Index',
      expandMode: 'compact',
      entry: {
        id: 'btree-index',
        term: 'B-Tree Index',
        aliases: ['B+ tree'],
        domain: 'database',
        category: 'indexing',
        subcategory: 'index-types',
        short: 'Default balanced tree index',
        definition: 'Keeps keys sorted in balanced leaf pages.',
        prompt_snippet: 'Use default B-tree indexes for equality and ranges.',
        avoid: 'Avoid for leading-wildcard LIKE.',
        related: ['hash-index'],
        tags: ['database', 'indexing'],
        sources: ['https://www.postgresql.org/docs/current/indexes-types.html'],
      },
    };
    expect(isTokensEmpty([glossaryToken])).toBe(false);
    const out = serializeComposerTokens([
      { kind: 'text', text: 'Use ' },
      glossaryToken,
      { kind: 'text', text: ' for the orders table ' },
      { ...glossaryToken, id: 'g2' },
    ]);
    // The sentence keeps reading naturally; details follow once, after the text.
    expect(
      out.prompt.startsWith('Use [B-Tree Index] for the orders table [B-Tree Index]\n\n'),
    ).toBe(true);
    expect(out.prompt).toContain('Glossary terms:');
    expect(out.prompt.split('**B-Tree Index** (btree-index)')).toHaveLength(2);
    expect(out.prompt).toContain('Definition: Keeps keys sorted in balanced leaf pages.');
    expect(out.prompt).toContain('Guidance: Use default B-tree indexes for equality and ranges.');
    expect(out.prompt).not.toContain('Avoid:');
    expect(serializeComposerTokens([{ kind: 'text', text: 'plain' }]).prompt).toBe('plain');
  });
});
