import type { Clip, VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import {
  addEffect,
  addKeyframe,
  moveKeyframe,
  removeEffect,
  removeKeyframe,
  removeTransition,
  setEffectEasing,
  setEffectParam,
  setEffectVariant,
  setKeyframeEasing,
  setTransition,
} from './edit';

function makeClip(overrides: Partial<Clip> = {}): Clip {
  return {
    id: 'c1',
    kind: 'image',
    name: 'Img',
    start: 0,
    duration: 3,
    trimIn: 0,
    assetPath: 'images/a.png',
    layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
    ...overrides,
  };
}

function makeSpec(clips: Clip[] = [makeClip()]): VideoSpec {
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
        title: 'Shot 1',
        description: '',
        duration: 5,
        camera: { preset: 'orbit', speed: 1, distance: 1, easing: 'linear', extra: {} },
        params: [{ key: 'speed', label: 'Speed', value: 1, min: 0, max: 5, step: 0.1 }],
        assets: [],
      },
    ],
    version: 3,
    tracks: [{ id: 't1', name: 'Main', hidden: false, clips }],
  };
}

describe('animation edit operations', () => {
  it('returns the exact same spec reference for missing clips or invalid edits', () => {
    const spec = makeSpec();
    expect(addKeyframe(spec, 'missing', 'opacity', 0, 1, 'linear')).toBe(spec);
    expect(removeKeyframe(spec, 'missing', 'opacity', 0)).toBe(spec);
    expect(moveKeyframe(spec, 'missing', 'opacity', 0, 1)).toBe(spec);
    expect(setKeyframeEasing(spec, 'missing', 'opacity', 0, 'linear')).toBe(spec);
    expect(addEffect(spec, 'missing', 'blur').spec).toBe(spec);
    expect(removeEffect(spec, 'missing', 'fx-blur-1')).toBe(spec);
    expect(setEffectParam(spec, 'missing', 'fx-blur-1', 'amount', 0.5)).toBe(spec);
    expect(setEffectVariant(spec, 'missing', 'fx-textIn-1', 'pop')).toBe(spec);
    expect(setEffectEasing(spec, 'missing', 'fx-blur-1', 'linear')).toBe(spec);
    expect(removeTransition(spec, 'missing')).toBe(spec);
    expect(addKeyframe(spec, 'c1', 'opacity', 0.5, 1.5, 'linear')).toBe(spec);
    expect(addKeyframe(spec, 'c1', 'opacity', 0.5, 0.5, 'unknown')).toBe(spec);
    expect(addKeyframe(spec, 'c1', 'color', 0.5, '#ffffff', 'linear')).toBe(spec);
  });

  it('moves keyframes and keeps them sorted, updates easing', () => {
    let spec = makeSpec();
    spec = addKeyframe(spec, 'c1', 'x', 0.5, 0.2, 'linear');
    spec = addKeyframe(spec, 'c1', 'x', 2.0, 0.8, 'linear');
    spec = moveKeyframe(spec, 'c1', 'x', 0.5, 2.5);
    expect(spec.tracks[0]?.clips[0]?.keyframes?.x?.map((k) => k.t)).toEqual([2.0, 2.5]);

    const colliding = moveKeyframe(spec, 'c1', 'x', 2.0, 2.5);
    expect(colliding).toBe(spec);

    spec = setKeyframeEasing(spec, 'c1', 'x', 2.0, 'cubic');
    expect(spec.tracks[0]?.clips[0]?.keyframes?.x?.[0]?.easing).toBe('cubic');
  });

  it('adds effects with smallest free id and removes effect keyframes on removeEffect', () => {
    let spec = makeSpec();
    const first = addEffect(spec, 'c1', 'blur');
    expect(first.effectId).toBe('fx-blur-1');
    const second = addEffect(first.spec, 'c1', 'blur');
    expect(second.effectId).toBe('fx-blur-2');
    const afterDel = removeEffect(second.spec, 'c1', 'fx-blur-1');
    const third = addEffect(afterDel, 'c1', 'blur');
    expect(third.effectId).toBe('fx-blur-1');

    spec = addKeyframe(first.spec, 'c1', 'fx.fx-blur-1.amount', 0.5, 0.7, 'linear');
    spec = addKeyframe(spec, 'c1', 'opacity', 0.5, 0.5, 'linear');
    spec = removeEffect(spec, 'c1', 'fx-blur-1');
    expect(spec.tracks[0]?.clips[0]?.effects).toBeUndefined();
    expect(spec.tracks[0]?.clips[0]?.keyframes?.['fx.fx-blur-1.amount']).toBeUndefined();
    expect(spec.tracks[0]?.clips[0]?.keyframes?.opacity).toHaveLength(1);
  });

  it('sets effect param, variant and easing with validation', () => {
    const textClip = makeClip({
      id: 'txt',
      kind: 'text',
      assetPath: undefined,
      text: { content: 'Hi', size: 0.1, color: '#ffffff', weight: 400 },
    });
    const added = addEffect(makeSpec([textClip]), 'txt', 'textIn');
    let spec = setEffectParam(added.spec, 'txt', added.effectId, 'duration', 1.2);
    spec = setEffectVariant(spec, 'txt', added.effectId, 'slideUp');
    spec = setEffectEasing(spec, 'txt', added.effectId, 'cubic');
    const fx = spec.tracks[0]?.clips[0]?.effects?.[0];
    expect(fx?.params.duration).toBe(1.2);
    expect(fx?.variant).toBe('slideUp');
    expect(fx?.easing).toBe('cubic');
    expect(setEffectVariant(spec, 'txt', added.effectId, 'invalid')).toBe(spec);
    expect(setEffectParam(spec, 'txt', added.effectId, 'duration', 99)).toBe(spec);
  });

  it('adds, replaces and removes transitions with smallest free id', () => {
    const a = makeClip({ id: 'a', start: 0, duration: 2 });
    const b = makeClip({ id: 'b', start: 2, duration: 2 });
    const c = makeClip({ id: 'c', start: 4, duration: 2 });
    const spec = makeSpec([a, b, c]);

    const t1 = setTransition(spec, 'a', 'b', 'crossfade', 0.8, 'easeInOut');
    expect(t1.transitionId).toBe('tr-1');
    const t2 = setTransition(t1.spec, 'a', 'b', 'wipeLeft', 0.6, 'linear');
    expect(t2.transitionId).toBe('tr-1');
    expect(t2.spec.transitions?.[0]?.kind).toBe('wipeLeft');

    const t3 = setTransition(t2.spec, 'b', 'c', 'slideLeft', 0.5, '');
    expect(t3.transitionId).toBe('tr-2');

    // Rejects non-adjacent or out-of-range duration
    expect(setTransition(spec, 'a', 'c', 'crossfade', 0.5, '').spec).toBe(spec);
    expect(setTransition(spec, 'a', 'b', 'crossfade', 2.5, '').spec).toBe(spec);

    const removed = removeTransition(t3.spec, 'tr-1');
    expect(removed.transitions?.map((t) => t.id)).toEqual(['tr-2']);
    const reused = setTransition(removed, 'a', 'b', 'crossfade', 0.5, '');
    expect(reused.transitionId).toBe('tr-1');
  });
});
