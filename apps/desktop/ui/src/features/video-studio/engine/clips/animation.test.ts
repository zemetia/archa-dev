import type { Clip, VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import {
  duplicateClip,
  moveClip,
  removeClip,
  retimeShot,
  splitClip,
  trimClipEnd,
  trimClipStart,
} from './edit';

function makeSpec(clips: Clip[], transitions: VideoSpec['transitions'] = []): VideoSpec {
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
        duration: 6,
        camera: { preset: 'orbit', speed: 1, distance: 1, easing: 'linear', extra: {} },
        params: [],
        assets: [],
      },
    ],
    version: 3,
    tracks: [{ id: 't1', name: 'Main', hidden: false, clips }],
    ...(transitions && transitions.length > 0 ? { transitions } : {}),
  };
}

function makeClip(
  id: string,
  start: number,
  duration: number,
  overrides: Partial<Clip> = {},
): Clip {
  return {
    id,
    kind: 'image',
    name: id,
    start,
    duration,
    trimIn: 0,
    assetPath: 'images/a.png',
    layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
    ...overrides,
  };
}

describe('clip operations with animation', () => {
  it('splitClip splits keyframes with boundary values, splits fadeIn/fadeOut, keeps edge transitions', () => {
    const a = makeClip('a', 0, 2);
    const b = makeClip('b', 2, 4, {
      keyframes: {
        opacity: [
          { t: 0, value: 0, easing: 'linear' },
          { t: 4, value: 1, easing: 'linear' },
        ],
      },
      effects: [
        { id: 'fx-fadeIn-1', kind: 'fadeIn', variant: '', easing: '', params: { duration: 0.5 } },
        { id: 'fx-fadeOut-1', kind: 'fadeOut', variant: '', easing: '', params: { duration: 0.5 } },
        { id: 'fx-blur-1', kind: 'blur', variant: '', easing: '', params: { amount: 0.3 } },
      ],
    });
    const c = makeClip('c', 6, 2);
    const spec = makeSpec(
      [a, b, c],
      [
        { id: 'tr-1', from: 'a', to: 'b', kind: 'crossfade', duration: 0.5, easing: '' },
        { id: 'tr-2', from: 'b', to: 'c', kind: 'slideLeft', duration: 0.5, easing: '' },
      ],
    );

    const out = splitClip(spec, 'b', 4);
    const clips = out.tracks[0]?.clips ?? [];
    expect(clips).toHaveLength(4);
    const left = clips[1];
    const right = clips[2];

    expect(left?.keyframes?.opacity).toEqual([
      { t: 0, value: 0, easing: 'linear' },
      { t: 2, value: 0.5, easing: 'linear' },
    ]);
    expect(right?.keyframes?.opacity).toEqual([
      { t: 0, value: 0.5, easing: 'linear' },
      { t: 2, value: 1, easing: 'linear' },
    ]);
    expect(left?.effects?.map((e) => e.kind)).toEqual(['fadeIn', 'blur']);
    expect(right?.effects?.map((e) => e.kind)).toEqual(['fadeOut', 'blur']);

    // Incoming transition stays on left (`to: 'b'`), outgoing moves to right (`from: right.id`).
    // No transition is created at the split cut.
    expect(out.transitions).toEqual([
      { id: 'tr-1', from: 'a', to: left?.id, kind: 'crossfade', duration: 0.5, easing: '' },
      { id: 'tr-2', from: right?.id, to: 'c', kind: 'slideLeft', duration: 0.5, easing: '' },
    ]);
  });

  it('trimClipStart shifts keyframes and inserts boundary keyframe at t=0', () => {
    const clip = makeClip('a', 0, 4, {
      keyframes: {
        opacity: [
          { t: 0, value: 0, easing: 'linear' },
          { t: 4, value: 1, easing: 'linear' },
        ],
      },
    });
    const out = trimClipStart(makeSpec([clip]), 'a', 1);
    const trimmed = out.tracks[0]?.clips[0];
    expect(trimmed?.duration).toBe(3);
    expect(trimmed?.keyframes?.opacity).toEqual([
      { t: 0, value: 0.25, easing: 'linear' },
      { t: 3, value: 1, easing: 'linear' },
    ]);
  });

  it('trimClipEnd clamps keyframes, inserts boundary at new end, and shrinks transitions', () => {
    const a = makeClip('a', 0, 4, {
      keyframes: {
        opacity: [
          { t: 0, value: 0, easing: 'linear' },
          { t: 4, value: 1, easing: 'linear' },
        ],
      },
    });
    const out = trimClipEnd(makeSpec([a]), 'a', 2);
    expect(out.tracks[0]?.clips[0]?.keyframes?.opacity).toEqual([
      { t: 0, value: 0, easing: 'linear' },
      { t: 2, value: 0.5, easing: 'linear' },
    ]);
  });

  it('duplicateClip copies keyframes and effects but does not copy transitions', () => {
    const a = makeClip('a', 0, 2, {
      keyframes: { opacity: [{ t: 0, value: 0, easing: 'linear' }] },
      effects: [
        { id: 'fx-blur-1', kind: 'blur', variant: '', easing: '', params: { amount: 0.4 } },
      ],
    });
    const b = makeClip('b', 2, 2);
    const spec = makeSpec(
      [a, b],
      [{ id: 'tr-1', from: 'a', to: 'b', kind: 'crossfade', duration: 0.5, easing: '' }],
    );

    const out = duplicateClip(spec, 'a');
    const copy = out.tracks[0]?.clips.find((c) => c.id !== 'a' && c.id !== 'b');
    expect(copy?.keyframes).toEqual(a.keyframes);
    expect(copy?.effects).toEqual(a.effects);
    expect(out.transitions).toHaveLength(1);
  });

  it('removeClip, moveClip, and retimeShot sanitize transitions', () => {
    const a = makeClip('a', 0, 2);
    const b = makeClip('b', 2, 2);
    const spec = makeSpec(
      [a, b],
      [{ id: 'tr-1', from: 'a', to: 'b', kind: 'crossfade', duration: 0.5, easing: '' }],
    );

    expect(removeClip(spec, 'a').transitions).toBeUndefined();
    expect(moveClip(spec, 'b', 5).transitions).toBeUndefined();

    const sceneA = makeClip('sa', 0, 6, { kind: 'scene', shotId: 's1', assetPath: undefined });
    const sceneB = makeClip('sb', 6, 2, { kind: 'image' });
    const sceneSpec = makeSpec(
      [sceneA, sceneB],
      [{ id: 'tr-1', from: 'sa', to: 'sb', kind: 'crossfade', duration: 0.8, easing: '' }],
    );
    const retimed = retimeShot(sceneSpec, 's1', 0.4);
    expect(retimed.transitions?.[0]?.duration).toBe(0.4);
  });
});
