import { describe, expect, it } from 'vitest';
import { applySelection } from './selection';

const ordered = ['a', 'b', 'c', 'd', 'e'];

describe('applySelection', () => {
  it('replaces selection on single click', () => {
    expect(applySelection(['a', 'b'], 'd', 'single', ordered, 'a')).toEqual({
      selected: ['d'],
      anchor: 'd',
    });
  });

  it('toggles clicked item in and out', () => {
    expect(applySelection(['a'], 'c', 'toggle', ordered, 'a')).toEqual({
      selected: ['a', 'c'],
      anchor: 'c',
    });
    expect(applySelection(['a', 'c'], 'a', 'toggle', ordered, 'c')).toEqual({
      selected: ['c'],
      anchor: 'a',
    });
  });

  it('selects inclusive range in either direction and keeps anchor', () => {
    expect(applySelection(['b'], 'd', 'range', ordered, 'b')).toEqual({
      selected: ['b', 'c', 'd'],
      anchor: 'b',
    });
    expect(applySelection(['d'], 'b', 'range', ordered, 'd')).toEqual({
      selected: ['b', 'c', 'd'],
      anchor: 'd',
    });
  });

  it('falls back to single selection when anchor is missing', () => {
    expect(applySelection([], 'c', 'range', ordered, null)).toEqual({
      selected: ['c'],
      anchor: 'c',
    });
    expect(applySelection([], 'c', 'range', ordered, 'missing')).toEqual({
      selected: ['c'],
      anchor: 'c',
    });
  });
});
