import type { Clip, VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import {
  clampKeyframesToClip,
  editValue,
  keyframeState,
  neighborKeyframeTime,
  toggleKeyframe,
} from './authoring';
import { addEffect, addKeyframe } from './edit';

function makeSpec(clip: Clip): VideoSpec {
  return {
    id: 'v1',
    name: 'Test',
    prompt: '',
    aspect: { width: 16, height: 9 },
    resolution: 1080,
    fps: 30,
    style: '3d',
    shots: [
      {
        id: 's1',
        title: 'S1',
        description: '',
        duration: 5,
        camera: { preset: 'orbit', speed: 1, distance: 1, easing: 'linear', extra: {} },
        params: [{ key: 'speed', label: 'Speed', value: 1, min: 0, max: 5, step: 0.1 }],
        assets: [],
      },
    ],
    version: 3,
    tracks: [{ id: 't1', name: 'Main', hidden: false, clips: [clip] }],
  };
}

function sceneClip(): Clip {
  return {
    id: 'c1',
    kind: 'scene',
    name: 'Scene',
    start: 0,
    duration: 4,
    trimIn: 0,
    shotId: 's1',
    layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
  };
}

describe('animation authoring helpers', () => {
  it('reports keyframeState and toggles keyframes', () => {
    let spec = makeSpec(sceneClip());
    expect(keyframeState(spec.tracks[0]?.clips[0] as Clip, 'opacity', 1)).toBe('none');

    spec = toggleKeyframe(spec, 'c1', 'opacity', 1, 0.4, 'linear');
    expect(keyframeState(spec.tracks[0]?.clips[0] as Clip, 'opacity', 1)).toBe('on-key');
    expect(keyframeState(spec.tracks[0]?.clips[0] as Clip, 'opacity', 2)).toBe('animated');

    spec = toggleKeyframe(spec, 'c1', 'opacity', 1.0005, 0.9, 'linear');
    expect(keyframeState(spec.tracks[0]?.clips[0] as Clip, 'opacity', 1)).toBe('none');
  });

  it('editValue writes static values when not animated and keyframes when animated', () => {
    let spec = makeSpec(sceneClip());
    spec = editValue(spec, 'c1', 'opacity', 1, 0.6);
    expect(spec.tracks[0]?.clips[0]?.layout.opacity).toBe(0.6);
    expect(spec.tracks[0]?.clips[0]?.keyframes).toBeUndefined();

    // param.* static belongs to shot -> no-op when not animated
    const unchanged = editValue(spec, 'c1', 'param.speed', 1, 2.5);
    expect(unchanged).toBe(spec);

    // Once animated, editValue adds/updates keyframe at tc
    spec = addKeyframe(spec, 'c1', 'param.speed', 0, 1, 'linear');
    spec = editValue(spec, 'c1', 'param.speed', 2, 3, 'cubic');
    expect(spec.tracks[0]?.clips[0]?.keyframes?.['param.speed']).toEqual([
      { t: 0, value: 1, easing: 'linear' },
      { t: 2, value: 3, easing: 'cubic' },
    ]);

    // Effect param static edit
    const withFx = addEffect(spec, 'c1', 'blur');
    const fxEdited = editValue(withFx.spec, 'c1', `fx.${withFx.effectId}.amount`, 1, 0.8);
    expect(fxEdited.tracks[0]?.clips[0]?.effects?.[0]?.params.amount).toBe(0.8);
  });

  it('finds neighbor keyframe times across one or all properties', () => {
    let spec = makeSpec(sceneClip());
    spec = addKeyframe(spec, 'c1', 'x', 0.5, 0.2, 'linear');
    spec = addKeyframe(spec, 'c1', 'x', 2.5, 0.8, 'linear');
    spec = addKeyframe(spec, 'c1', 'opacity', 1.2, 0.5, 'linear');
    const clip = spec.tracks[0]?.clips[0] as Clip;

    expect(neighborKeyframeTime(clip, 'x', 1.2, 'prev')).toBe(0.5);
    expect(neighborKeyframeTime(clip, 'x', 1.2, 'next')).toBe(2.5);
    expect(neighborKeyframeTime(clip, 'x', 0.5, 'prev')).toBeNull();
    expect(neighborKeyframeTime(clip, null, 1.2, 'prev')).toBe(0.5);
    expect(neighborKeyframeTime(clip, null, 0.6, 'next')).toBe(1.2);
  });

  it('clamps keyframes to clip duration', () => {
    const clip: Clip = {
      ...sceneClip(),
      duration: 2,
      keyframes: {
        opacity: [
          { t: -0.2, value: 0, easing: 'linear' },
          { t: 1, value: 0.5, easing: 'linear' },
          { t: 2 + 5e-7, value: 1, easing: 'linear' },
          { t: 3, value: 0, easing: 'linear' },
        ],
      },
    };
    const clamped = clampKeyframesToClip(clip);
    expect(clamped.keyframes?.opacity?.map((k) => k.t)).toEqual([1, 2]);
    expect(clampKeyframesToClip(clamped)).toBe(clamped);
  });
});
