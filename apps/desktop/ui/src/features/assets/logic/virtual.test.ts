import { describe, expect, it } from 'vitest';
import { gridColumns, visibleRange } from './virtual';

describe('visibleRange', () => {
  it('returns empty range when total or rowHeight is non-positive', () => {
    expect(visibleRange(0, 400, 40, 0)).toEqual({
      start: 0,
      end: 0,
      padTop: 0,
      padBottom: 0,
    });
    expect(visibleRange(0, 400, 0, 100)).toEqual({
      start: 0,
      end: 0,
      padTop: 0,
      padBottom: 0,
    });
  });

  it('computes overscanned slice and spacer heights', () => {
    expect(visibleRange(400, 200, 40, 50, 2)).toEqual({
      start: 8,
      end: 17,
      padTop: 320,
      padBottom: 1320,
    });
  });

  it('clamps range within total bounds', () => {
    expect(visibleRange(0, 200, 50, 6, 4)).toEqual({
      start: 0,
      end: 6,
      padTop: 0,
      padBottom: 0,
    });
  });
});

describe('gridColumns', () => {
  it('computes columns that fit with gaps and never returns less than 1', () => {
    expect(gridColumns(0, 120, 12)).toBe(1);
    expect(gridColumns(100, 120, 12)).toBe(1);
    expect(gridColumns(252, 120, 12)).toBe(2);
    expect(gridColumns(400, 120, 12)).toBe(3);
    expect(gridColumns(400, 0, 12)).toBe(1);
  });
});
