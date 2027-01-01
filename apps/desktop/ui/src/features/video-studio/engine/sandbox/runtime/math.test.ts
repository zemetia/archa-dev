import { describe, expect, it } from 'vitest';
import { MAX_VFOV, REFERENCE_RATIO, REFERENCE_VFOV } from '../../types';
import { clamp, createRand, ease, layerFrameSize, lerp, noise, rand, vfovFor } from './math';

describe('rand / createRand', () => {
  it('is stateless and deterministic for the same input', () => {
    const r = createRand(42);
    const a = r(7);
    const b = r(99);
    expect(r(7)).toBe(a);
    expect(r(99)).toBe(b);
    expect(rand(123)).toBe(rand(123));
  });

  it('always returns values in [0, 1)', () => {
    const r = createRand(1337);
    for (let i = -50; i < 200; i += 1) {
      const v = r(i);
      expect(v).toBeGreaterThanOrEqual(0);
      expect(v).toBeLessThan(1);
    }
    expect(r(0.5)).toBeGreaterThanOrEqual(0);
    expect(r(0.5)).toBeLessThan(1);
  });

  it('produces different sequences for different seeds', () => {
    const r1 = createRand(1);
    const r2 = createRand(2);
    expect(r1(5)).not.toBe(r2(5));
  });
});

describe('clamp and lerp', () => {
  it('clamps to bounds', () => {
    expect(clamp(-2, 0, 1)).toBe(0);
    expect(clamp(0.4, 0, 1)).toBe(0.4);
    expect(clamp(5, 0, 1)).toBe(1);
  });

  it('interpolates linearly', () => {
    expect(lerp(10, 20, 0)).toBe(10);
    expect(lerp(10, 20, 0.5)).toBe(15);
    expect(lerp(10, 20, 1)).toBe(20);
  });
});

describe('ease', () => {
  const names = ['linear', 'easeIn', 'easeOut', 'easeInOut', 'cubic', 'expo'] as const;

  it('maps 0 to 0 and 1 to 1 and clamps out-of-range inputs', () => {
    for (const name of names) {
      expect(ease[name](0)).toBe(0);
      expect(ease[name](1)).toBe(1);
      expect(ease[name](-1)).toBe(0);
      expect(ease[name](2)).toBe(1);
    }
  });

  it('matches easeIn = x^2', () => {
    expect(ease.easeIn(0.5)).toBeCloseTo(0.25, 6);
  });

  it('is monotonic on [0, 1]', () => {
    for (const name of names) {
      let prev = -1;
      for (let i = 0; i <= 20; i += 1) {
        const val = ease[name](i / 20);
        expect(val).toBeGreaterThanOrEqual(prev);
        prev = val;
      }
    }
  });
});

describe('noise', () => {
  it('is deterministic and in [0, 1)', () => {
    expect(noise(1.2, 3.4, 5.6)).toBe(noise(1.2, 3.4, 5.6));
    const v = noise(0.3, 0.7, 0.1);
    expect(v).toBeGreaterThanOrEqual(0);
    expect(v).toBeLessThan(1);
  });
});

describe('vfovFor', () => {
  it('returns REFERENCE_VFOV at 16:9', () => {
    expect(vfovFor(REFERENCE_RATIO)).toBeCloseTo(REFERENCE_VFOV, 5);
  });

  it('widens for portrait and clamps to MAX_VFOV', () => {
    const portrait = vfovFor(9 / 16);
    expect(portrait).toBeGreaterThan(REFERENCE_VFOV);
    expect(portrait).toBeLessThanOrEqual(MAX_VFOV);
    expect(vfovFor(0.1)).toBe(MAX_VFOV);
  });
});

describe('layerFrameSize', () => {
  it('scales deeper layers up by perspective factor', () => {
    const front = layerFrameSize(40, 16 / 9, 0, 6);
    const back = layerFrameSize(40, 16 / 9, -6, 6);
    expect(back.width).toBeCloseTo(front.width * 2, 5);
    expect(back.height).toBeCloseTo(front.height * 2, 5);
  });
});
