import type { Keyframe } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { colorAt, numberAt, valueAt } from './interpolate';

describe('valueAt', () => {
  it('returns fallback when there are no keyframes', () => {
    expect(valueAt([], 1, 42)).toBe(42);
    expect(valueAt([], 1, '#abcdef')).toBe('#abcdef');
  });

  it('holds the first value before the first keyframe and last after the last', () => {
    const kfs: Keyframe[] = [
      { t: 1, value: 10, easing: 'linear' },
      { t: 3, value: 30, easing: 'linear' },
    ];
    expect(valueAt(kfs, 0, 0)).toBe(10);
    expect(valueAt(kfs, 1, 0)).toBe(10);
    expect(valueAt(kfs, 3, 0)).toBe(30);
    expect(valueAt(kfs, 5, 0)).toBe(30);
  });

  it('interpolates numbers using the left keyframe easing', () => {
    const kfs: Keyframe[] = [
      { t: 0, value: 0, easing: 'easeIn' },
      { t: 2, value: 100, easing: 'linear' },
    ];
    // u = 0.5 -> easeIn(0.5) = 0.25 -> 25
    expect(numberAt(kfs, 1, 0)).toBeCloseTo(25);
  });

  it('interpolates hex colors per RGB channel and outputs lowercase', () => {
    const kfs: Keyframe[] = [
      { t: 0, value: '#000000', easing: 'linear' },
      { t: 2, value: '#FFFFFF', easing: 'linear' },
    ];
    expect(colorAt(kfs, 1, '#123456')).toBe('#808080');
  });

  it('returns the left value for mixed types or non-hex strings', () => {
    const mixed: Keyframe[] = [
      { t: 0, value: 5, easing: 'linear' },
      { t: 2, value: '#ffffff', easing: 'linear' },
    ];
    expect(valueAt(mixed, 1, 0)).toBe(5);

    const strings: Keyframe[] = [
      { t: 0, value: 'red', easing: 'linear' },
      { t: 2, value: 'blue', easing: 'linear' },
    ];
    expect(valueAt(strings, 1, 'green')).toBe('red');
  });

  it('typed wrappers fall back when resolved type mismatches', () => {
    const strKf: Keyframe[] = [{ t: 0, value: '#ff0000', easing: 'linear' }];
    const numKf: Keyframe[] = [{ t: 0, value: 12, easing: 'linear' }];
    expect(numberAt(strKf, 0, 7)).toBe(7);
    expect(colorAt(numKf, 0, '#000000')).toBe('#000000');
  });
});
