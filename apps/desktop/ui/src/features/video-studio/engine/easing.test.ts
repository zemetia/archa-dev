import { describe, expect, it } from 'vitest';
import { EASING_IDS, ease, easingFns } from './easing';

describe('easing', () => {
  it('covers all easing ids from camera-presets.json', () => {
    expect(Object.keys(easingFns).sort()).toEqual([...EASING_IDS].sort());
  });

  it('hits 0 and 1 endpoints for every easing', () => {
    for (const id of EASING_IDS) {
      expect(ease(id, 0)).toBe(0);
      expect(ease(id, 1)).toBe(1);
    }
  });

  it('is monotonically non-decreasing across [0, 1]', () => {
    const steps = 100;
    for (const id of EASING_IDS) {
      let prev = ease(id, 0);
      for (let i = 1; i <= steps; i++) {
        const next = ease(id, i / steps);
        expect(next).toBeGreaterThanOrEqual(prev - 1e-12);
        prev = next;
      }
    }
  });

  it('clamps inputs outside [0, 1]', () => {
    for (const id of EASING_IDS) {
      expect(ease(id, -5)).toBe(0);
      expect(ease(id, 5)).toBe(1);
    }
  });

  it('falls back to easeInOut for unknown ids', () => {
    expect(ease('unknown-curve', 0.25)).toBe(ease('easeInOut', 0.25));
    expect(ease('unknown-curve', 0.75)).toBe(ease('easeInOut', 0.75));
  });
});
