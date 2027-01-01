import type { VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { ASPECT_PRESETS } from './aspect';
import {
  applyPixelEdit,
  estimateExport,
  formatBytes,
  formatSeconds,
  matchPreset,
  outputSize,
  pixelError,
  resolutionError,
} from './format';

const shot = { duration: 5 } as unknown as VideoSpec['shots'][number];
const spec = (over: Partial<VideoSpec> = {}): VideoSpec =>
  ({
    aspect: { width: 16, height: 9 },
    resolution: 1080,
    fps: 30,
    shots: [shot],
    tracks: [],
    ...over,
  }) as VideoSpec;

describe('outputSize', () => {
  it('uses the short side', () => {
    expect(outputSize({ width: 16, height: 9 }, 1080)).toEqual({
      width: 1920,
      height: 1080,
      capped: false,
    });
    expect(outputSize({ width: 9, height: 16 }, 1080)).toEqual({
      width: 1080,
      height: 1920,
      capped: false,
    });
    expect(outputSize({ width: 16, height: 9 }, 2160)?.width).toBe(3840);
  });
  it('always returns even sizes', () => {
    const s = outputSize({ width: 4, height: 5 }, 721);
    expect((s?.width ?? 1) % 2).toBe(0);
    expect((s?.height ?? 1) % 2).toBe(0);
  });
  it('caps ultrawide 4K to 4096 and says so', () => {
    const s = outputSize({ width: 21, height: 9 }, 2160);
    expect(s?.width).toBeLessThanOrEqual(4096);
    expect(s?.capped).toBe(true);
  });
});

describe('validation', () => {
  it('rejects out-of-range resolution', () => {
    expect(resolutionError(100)).toMatch(/240/);
    expect(resolutionError(3000)).toMatch(/2160/);
    expect(resolutionError(1080)).toBeNull();
    expect(resolutionError(1080.5)).not.toBeNull();
  });
  it('rejects bad pixel sizes', () => {
    expect(pixelError(10)).toMatch(/64/);
    expect(pixelError(5000)).toMatch(/4096/);
    expect(pixelError(1080)).toBeNull();
  });
});

describe('applyPixelEdit', () => {
  const cur = { aspect: { width: 16, height: 9 }, resolution: 1080 };
  it('locked: keeps the ratio and changes the resolution', () => {
    expect(applyPixelEdit(cur, { axis: 'width', value: 1280 }, true)).toEqual({
      aspect: cur.aspect,
      resolution: 720,
    });
    expect(applyPixelEdit(cur, { axis: 'height', value: 720 }, true)?.resolution).toBe(720);
  });
  it('unlocked: changes the ratio', () => {
    expect(applyPixelEdit(cur, { axis: 'width', value: 1080 }, false)).toEqual({
      aspect: { width: 1080, height: 1080 },
      resolution: 1080,
    });
  });
  it('refuses invalid input', () => {
    expect(applyPixelEdit(cur, { axis: 'width', value: 10 }, true)).toBeNull();
  });
});

describe('matchPreset', () => {
  it('finds reduced ratios and reports custom as -1', () => {
    expect(matchPreset({ width: 1920, height: 1080 }, ASPECT_PRESETS)).toBeGreaterThanOrEqual(0);
    expect(matchPreset({ width: 7, height: 5 }, ASPECT_PRESETS)).toBe(-1);
  });
});

describe('estimateExport', () => {
  it('sums frames and flags heavy 4K', () => {
    const e = estimateExport(spec(), 'mp4');
    expect(e?.frames).toBe(150);
    expect(e?.durationSeconds).toBe(5);
    expect(e?.heavy).toBe(false);
    expect(estimateExport(spec({ resolution: 2160 }), 'mp4')?.heavy).toBe(true);
  });
  it('measures the timeline, not the shots', () => {
    const tracks = [
      { id: 't1', name: 'x', hidden: false, clips: [{ start: 0, duration: 3 }] },
    ] as unknown as VideoSpec['tracks'];
    const e = estimateExport(spec({ tracks, shots: [shot, shot] }), 'mp4');
    expect(e?.durationSeconds).toBe(3);
    expect(e?.frames).toBe(90);
  });
  it('matches the measured 1080p speed and makes GIF slower', () => {
    const mp4 = estimateExport(spec(), 'mp4');
    expect(mp4?.seconds).toBeGreaterThan(5);
    expect(mp4?.seconds).toBeLessThan(12);
    expect((estimateExport(spec(), 'gif')?.seconds ?? 0) > (mp4?.seconds ?? 0)).toBe(true);
  });
  it('formats', () => {
    expect(formatBytes(2_500_000)).toBe('2.5 MB');
    expect(formatSeconds(12.4)).toBe('12 s');
    expect(formatSeconds(300)).toBe('5 min');
  });
});
