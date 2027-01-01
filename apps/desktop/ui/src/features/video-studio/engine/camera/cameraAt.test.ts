import cameraPresets from '@video-data/camera-presets.json';
import { describe, expect, it } from 'vitest';
import { type CameraSpec, HOME_POSITION, HOME_TARGET } from '../types';
import { cameraAt, listPresets } from './index';
import { PRESETS } from './presets';

function makeCamera(preset: string, overrides: Partial<CameraSpec> = {}): CameraSpec {
  return {
    preset,
    speed: 1,
    distance: 1,
    easing: 'linear',
    extra: {},
    ...overrides,
  };
}

describe('cameraAt', () => {
  it('has an implementation for every preset id in camera-presets.json and vice versa', () => {
    const jsonIds = cameraPresets.presets.map((p) => p.id).sort();
    const implIds = Object.keys(PRESETS).sort();
    expect(implIds).toEqual(jsonIds);
    expect(
      listPresets()
        .map((p) => p.id)
        .sort(),
    ).toEqual(jsonIds);
  });

  it('returns finite values for every preset across 0..duration and is deterministic', () => {
    const duration = 4;
    for (const preset of listPresets()) {
      const cam = makeCamera(preset.id);
      for (let i = 0; i <= 20; i++) {
        const t = (duration * i) / 20;
        const a = cameraAt(cam, t, duration);
        const b = cameraAt(cam, t, duration);
        expect(a).toEqual(b);
        for (const v of [...a.position, ...a.target, a.roll, a.fovScale, a.focus, a.aperture]) {
          expect(Number.isFinite(v)).toBe(true);
        }
      }
    }
  });

  it('computes dolly-in endpoints', () => {
    const cam = makeCamera('dolly-in', { distance: 1, easing: 'linear' });
    expect(cameraAt(cam, 0, 2).position).toEqual([0, 0, 6]);
    expect(cameraAt(cam, 2, 2).position).toEqual([0, 0, 3.5]);
  });

  it('computes orbit endpoints', () => {
    const cam = makeCamera('orbit', { distance: 1, easing: 'linear', extra: { degrees: 90 } });
    const start = cameraAt(cam, 0, 2);
    expect(start.position[0]).toBeCloseTo(0, 6);
    expect(start.position[1]).toBeCloseTo(0.6, 6);
    expect(start.position[2]).toBeCloseTo(6, 6);

    const end = cameraAt(cam, 2, 2);
    expect(end.position[0]).toBeCloseTo(6, 6);
    expect(end.position[1]).toBeCloseTo(0.6, 6);
    expect(end.position[2]).toBeCloseTo(0, 6);
  });

  it('reaches the end at half duration when speed is 2', () => {
    const cam = makeCamera('dolly-in', { speed: 2, easing: 'linear' });
    const half = cameraAt(cam, 1, 2);
    const full = cameraAt(cam, 2, 2);
    expect(half).toEqual(full);
    expect(half.position).toEqual([0, 0, 3.5]);
  });

  it('falls back to HOME for unknown presets without throwing', () => {
    const pose = cameraAt(makeCamera('does-not-exist'), 1, 2);
    expect(pose.position).toEqual(HOME_POSITION);
    expect(pose.target).toEqual(HOME_TARGET);
    expect(pose.roll).toBe(0);
    expect(pose.fovScale).toBe(1);
    expect(pose.focus).toBe(0.5);
    expect(pose.aperture).toBe(0);
  });
});
