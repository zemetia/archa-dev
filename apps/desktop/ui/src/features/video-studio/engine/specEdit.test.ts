import { describe, expect, it } from 'vitest';
import {
  addShotAsset,
  removeShot,
  renameShot,
  setAspect,
  setCameraExtra,
  setFps,
  setParam,
  setShotCamera,
  setShotDuration,
} from './specEdit';
import type { VideoSpec } from './types';

function makeSpec(): VideoSpec {
  return {
    id: 'v1',
    name: 'Demo',
    prompt: '',
    aspect: { width: 16, height: 9 },
    fps: 30,
    resolution: 1080,
    style: '3d',
    version: 2,
    tracks: [],
    shots: [
      {
        id: 's1',
        title: 'Intro',
        description: '',
        duration: 3,
        camera: { preset: 'dolly-in', speed: 1, distance: 1, easing: 'easeInOut', extra: {} },
        params: [
          { key: 'glow', label: 'Glow', value: 0.5, min: 0, max: 1 },
          { key: 'tint', label: 'Tint', value: '#ff00aa' },
        ],
        assets: [],
      },
      {
        id: 's2',
        title: 'Outro',
        description: '',
        duration: 2,
        camera: {
          preset: 'orbit',
          speed: 1,
          distance: 1,
          easing: 'linear',
          extra: { degrees: 90 },
        },
        params: [],
        assets: [],
      },
    ],
  };
}

describe('specEdit', () => {
  it('updates aspect and fps immutably', () => {
    const spec = makeSpec();
    const withAspect = setAspect(spec, { width: 9, height: 16 });
    expect(withAspect.aspect).toEqual({ width: 9, height: 16 });
    expect(spec.aspect).toEqual({ width: 16, height: 9 });

    expect(setFps(spec, 60).fps).toBe(60);
    expect(setFps(spec, 25)).toBe(spec);
  });

  it('clamps shot duration and ignores unknown shot ids', () => {
    const spec = makeSpec();
    expect(setShotDuration(spec, 's1', 0.1).shots[0]?.duration).toBe(0.5);
    expect(setShotDuration(spec, 's1', 99).shots[0]?.duration).toBe(60);
    expect(spec.shots[0]?.duration).toBe(3);
    expect(setShotDuration(spec, 'missing', 5)).toBe(spec);
  });

  it('validates and clamps camera patches', () => {
    const spec = makeSpec();
    const next = setShotCamera(spec, 's1', {
      preset: 'orbit',
      easing: 'cubic',
      speed: 5,
      distance: 0.01,
    });
    expect(next.shots[0]?.camera).toEqual({
      preset: 'orbit',
      easing: 'cubic',
      speed: 3,
      distance: 0.1,
      extra: {},
    });
    expect(spec.shots[0]?.camera.preset).toBe('dolly-in');

    const ignored = setShotCamera(spec, 's1', { preset: 'invalid', easing: 'invalid' });
    expect(ignored.shots[0]?.camera.preset).toBe('dolly-in');
    expect(ignored.shots[0]?.camera.easing).toBe('easeInOut');
    expect(setShotCamera(spec, 'missing', { speed: 2 })).toBe(spec);
  });

  it('sets camera extra values', () => {
    const spec = makeSpec();
    const next = setCameraExtra(spec, 's2', 'degrees', 180);
    expect(next.shots[1]?.camera.extra.degrees).toBe(180);
    expect(spec.shots[1]?.camera.extra.degrees).toBe(90);
    expect(setCameraExtra(spec, 'missing', 'degrees', 45)).toBe(spec);
  });

  it('clamps numeric params and validates hex colours', () => {
    const spec = makeSpec();
    expect(setParam(spec, 's1', 'glow', 5).shots[0]?.params[0]?.value).toBe(1);
    expect(setParam(spec, 's1', 'glow', -2).shots[0]?.params[0]?.value).toBe(0);
    expect(spec.shots[0]?.params[0]?.value).toBe(0.5);

    expect(setParam(spec, 's1', 'tint', '#112233').shots[0]?.params[1]?.value).toBe('#112233');
    expect(setParam(spec, 's1', 'tint', 'not-a-color')).toBe(spec);
    expect(setParam(spec, 's1', 'tint', '#fff')).toBe(spec);
    expect(setParam(spec, 's1', 'missing', 1)).toBe(spec);
    expect(setParam(spec, 'missing', 'glow', 0.2)).toBe(spec);
  });

  it('renames and removes shots immutably', () => {
    const spec = makeSpec();
    const renamed = renameShot(spec, 's1', 'Opening');
    expect(renamed.shots[0]?.title).toBe('Opening');
    expect(spec.shots[0]?.title).toBe('Intro');
    expect(renameShot(spec, 'missing', 'X')).toBe(spec);

    const removed = removeShot(spec, 's1');
    expect(removed.shots.map((s) => s.id)).toEqual(['s2']);
    expect(spec.shots.map((s) => s.id)).toEqual(['s1', 's2']);
    expect(removeShot(spec, 'missing')).toBe(spec);
  });
});

describe('addShotAsset', () => {
  it('adds a named picture once and keeps names unique', () => {
    const spec = makeSpec();
    const a = addShotAsset(spec, 's1', 'images/My Photo.png');
    expect(a.shots[0]?.assets).toEqual([{ name: 'my-photo', file: 'images/My Photo.png' }]);
    expect(addShotAsset(a, 's1', 'images/My Photo.png')).toBe(a);
    const b = addShotAsset(a, 's1', 'svg/my-photo.jpg');
    expect(b.shots[0]?.assets.map((x) => x.name)).toEqual(['my-photo', 'my-photo-2']);
  });

  it('gives 2.5D layers a starting depth and ignores unknown shots', () => {
    const spec = { ...makeSpec(), style: '2.5d' as const };
    expect(addShotAsset(spec, 's2', 'images/bg.png').shots[1]?.assets[0]?.depth).toBe(0.5);
    expect(addShotAsset(spec, 'nope', 'images/bg.png')).toBe(spec);
  });
});
