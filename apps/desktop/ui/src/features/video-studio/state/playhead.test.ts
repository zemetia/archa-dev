import type { Shot } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { advancePlayhead, clampPlayhead, formatTime, paramsFromShot } from './playhead';

describe('clampPlayhead', () => {
  it('clamps to [0, total]', () => {
    expect(clampPlayhead(-1, 10)).toBe(0);
    expect(clampPlayhead(0, 10)).toBe(0);
    expect(clampPlayhead(4.5, 10)).toBe(4.5);
    expect(clampPlayhead(12, 10)).toBe(10);
  });

  it('handles non-finite and zero totals', () => {
    expect(clampPlayhead(Number.NaN, 10)).toBe(0);
    expect(clampPlayhead(Number.POSITIVE_INFINITY, 10)).toBe(0);
    expect(clampPlayhead(3, 0)).toBe(0);
    expect(clampPlayhead(3, -5)).toBe(0);
  });
});

describe('advancePlayhead', () => {
  it('advances while remaining below total', () => {
    expect(advancePlayhead(1, 0.5, 5)).toEqual({ playhead: 1.5, playing: true });
  });

  it('stops at total when delta reaches or exceeds end', () => {
    expect(advancePlayhead(4.8, 0.2, 5)).toEqual({ playhead: 5, playing: false });
    expect(advancePlayhead(4.8, 2, 5)).toEqual({ playhead: 5, playing: false });
  });

  it('stops immediately on zero duration', () => {
    expect(advancePlayhead(0, 0.5, 0)).toEqual({ playhead: 0, playing: false });
  });

  it('ignores negative or non-finite deltas', () => {
    expect(advancePlayhead(2, -1, 5)).toEqual({ playhead: 2, playing: true });
    expect(advancePlayhead(2, Number.NaN, 5)).toEqual({ playhead: 2, playing: true });
  });
});

describe('paramsFromShot', () => {
  it('converts param specs to a key-value map', () => {
    const shot: Shot = {
      id: 's1',
      title: 'Intro',
      description: '',
      duration: 3,
      camera: { preset: 'dolly-in', speed: 1, distance: 1, easing: 'easeInOut', extra: {} },
      params: [
        { key: 'speed', label: 'Speed', value: 1.5, min: 0, max: 3 },
        { key: 'tint', label: 'Tint', value: '#ff00aa' },
      ],
      assets: [],
    };
    expect(paramsFromShot(shot)).toEqual({ speed: 1.5, tint: '#ff00aa' });
    expect(paramsFromShot(null)).toEqual({});
  });
});

describe('formatTime', () => {
  it('formats seconds as m:ss.d', () => {
    expect(formatTime(0)).toBe('0:00.0');
    expect(formatTime(4.29)).toBe('0:04.2');
    expect(formatTime(65.5)).toBe('1:05.5');
    expect(formatTime(-2)).toBe('0:00.0');
  });
});
