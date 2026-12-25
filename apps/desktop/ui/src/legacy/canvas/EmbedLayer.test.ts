import { describe, expect, it } from 'vitest';
import { MAX_LIVE_EMBEDS, selectActiveEmbedIds } from './EmbedLayer';

describe('selectActiveEmbedIds (LRU webview cap)', () => {
  it('caps active embeds at MAX_LIVE_EMBEDS (3) and drops least-recently-used entries', () => {
    const first = selectActiveEmbedIds([], ['a', 'b', 'c', 'd'], null);
    expect(MAX_LIVE_EMBEDS).toBe(3);
    expect([...first.activeIds]).toEqual(['b', 'c', 'd']);
    expect(first.order).toEqual(['b', 'c', 'd']);
  });

  it('drops off-screen candidates and preserves recency order', () => {
    const next = selectActiveEmbedIds(['a', 'b', 'c'], ['b', 'c', 'd'], null);
    expect(next.order).toEqual(['b', 'c', 'd']);
    expect(next.activeIds.has('a')).toBe(false);
    expect(next.activeIds.has('d')).toBe(true);
  });

  it('promotes the selected/interacting embed to newest so it is never evicted', () => {
    const promoted = selectActiveEmbedIds(['a', 'b', 'c'], ['a', 'b', 'c', 'd'], 'a');
    expect(promoted.order).toEqual(['c', 'd', 'a']);
    expect(promoted.activeIds.has('a')).toBe(true);
    expect(promoted.activeIds.has('b')).toBe(false);
  });
});
