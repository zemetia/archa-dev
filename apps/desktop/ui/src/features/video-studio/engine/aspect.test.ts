import { describe, expect, it } from 'vitest';
import {
  ASPECT_PRESETS,
  aspectLabel,
  aspectRatio,
  exportSize,
  fitRect,
  parseAspect,
  vfovFor,
} from './aspect';
import { MAX_VFOV, REFERENCE_RATIO, REFERENCE_VFOV } from './types';

describe('aspect', () => {
  it('defines the standard presets with use-names', () => {
    expect(ASPECT_PRESETS.map((p) => p.label)).toEqual([
      '9:16',
      '4:5',
      '3:4',
      '1:1',
      '4:3',
      '16:9',
      '21:9',
    ]);
    expect(ASPECT_PRESETS.every((p) => p.useName.length > 0)).toBe(true);
  });

  it('parses presets and free-form sizes', () => {
    expect(parseAspect('9:16')).toEqual({ width: 9, height: 16 });
    expect(parseAspect('1920x1080')).toEqual({ width: 1920, height: 1080 });
    expect(parseAspect(' 1080 X 1350 ')).toEqual({ width: 1080, height: 1350 });
    expect(parseAspect('0:5')).toBeNull();
    expect(parseAspect('-9:16')).toBeNull();
    expect(parseAspect('1.5:2')).toBeNull();
    expect(parseAspect('wide')).toBeNull();
    expect(parseAspect('16:9:4')).toBeNull();
  });

  it('reduces labels using gcd', () => {
    expect(aspectLabel({ width: 1920, height: 1080 })).toBe('16:9');
    expect(aspectLabel({ width: 9, height: 16 })).toBe('9:16');
    expect(aspectLabel({ width: 1080, height: 1080 })).toBe('1:1');
  });

  it('computes ratio', () => {
    expect(aspectRatio({ width: 16, height: 9 })).toBeCloseTo(16 / 9);
    expect(aspectRatio({ width: 9, height: 16 })).toBeCloseTo(9 / 16);
  });

  it('fits and centers rectangles inside a box with padding', () => {
    const landscape = fitRect({ width: 16, height: 9 }, 800, 600, 0);
    expect(landscape.width).toBeCloseTo(800);
    expect(landscape.height).toBeCloseTo(450);
    expect(landscape.x).toBeCloseTo(0);
    expect(landscape.y).toBeCloseTo(75);

    const portrait = fitRect({ width: 9, height: 16 }, 800, 600, 20);
    expect(portrait.height).toBeCloseTo(560);
    expect(portrait.width).toBeCloseTo(315);
    expect(portrait.x).toBeCloseTo((800 - 315) / 2);
    expect(portrait.y).toBeCloseTo(20);
  });

  it('keeps reference vfov for wide frames and matches horizontal fov for narrow frames', () => {
    expect(vfovFor(REFERENCE_RATIO)).toBe(REFERENCE_VFOV);
    expect(vfovFor(21 / 9)).toBe(REFERENCE_VFOV);

    const narrowRatio = 9 / 16;
    const vfov = vfovFor(narrowRatio);
    expect(vfov).toBeGreaterThan(REFERENCE_VFOV);
    expect(vfov).toBeLessThanOrEqual(MAX_VFOV);

    const refHfov = 2 * Math.atan(Math.tan((REFERENCE_VFOV * Math.PI) / 360) * REFERENCE_RATIO);
    const narrowHfov = 2 * Math.atan(Math.tan((vfov * Math.PI) / 360) * narrowRatio);
    expect(narrowHfov).toBeCloseTo(refHfov, 6);

    expect(vfovFor(0.1)).toBe(MAX_VFOV);
  });

  it('produces even export sizes matching Aspect::pixels', () => {
    expect(exportSize({ width: 16, height: 9 }, 1080)).toEqual({ width: 1920, height: 1080 });
    expect(exportSize({ width: 9, height: 16 }, 1080)).toEqual({ width: 1080, height: 1920 });
    expect(exportSize({ width: 1, height: 1 }, 1080)).toEqual({ width: 1080, height: 1080 });
    expect(exportSize({ width: 4, height: 5 }, 1080)).toEqual({ width: 1080, height: 1350 });
    expect(exportSize({ width: 21, height: 9 }, 1080)).toEqual({ width: 2520, height: 1080 });

    const odd = exportSize({ width: 7, height: 3 }, 721);
    expect(odd).not.toBeNull();
    expect((odd?.width ?? 1) % 2).toBe(0);
    expect((odd?.height ?? 1) % 2).toBe(0);
  });

  it('clamps short side and refuses extreme ratios', () => {
    expect(exportSize({ width: 1, height: 1 }, 10)).toEqual({ width: 64, height: 64 });
    expect(exportSize({ width: 1, height: 1 }, 8000)).toEqual({ width: 4096, height: 4096 });
    expect(exportSize({ width: 100, height: 1 }, 1080)).toBeNull();
  });
});
