import { describe, expect, it } from 'vitest';
import { KIND_CHIPS, SORT_OPTIONS, toggleKind } from './filters';

describe('filters', () => {
  it('defines the expected kind chips and sort options', () => {
    expect(KIND_CHIPS.map((c) => c.kind)).toEqual([
      'image',
      'svg',
      'video',
      'audio',
      'model3d',
      'texture',
      'font',
    ]);
    expect(SORT_OPTIONS.map((o) => o.value)).toEqual([
      'nameAsc',
      'nameDesc',
      'newest',
      'oldest',
      'largest',
      'smallest',
    ]);
  });

  it('toggles asset kinds without mutating the input array', () => {
    const initial: Array<'image' | 'svg'> = ['image'];
    const added = toggleKind(initial, 'video');
    expect(added).toEqual(['image', 'video']);
    expect(initial).toEqual(['image']);
    expect(toggleKind(added, 'image')).toEqual(['video']);
  });
});
