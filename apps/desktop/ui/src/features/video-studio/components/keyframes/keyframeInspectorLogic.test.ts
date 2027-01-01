import type { Clip, VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { moveSelectedKeyframe, parseField } from './keyframeInspectorLogic';

const clip: Clip = {
  id: 'c1',
  kind: 'image',
  name: 'Photo',
  start: 0,
  duration: 4,
  trimIn: 0,
  assetPath: 'images/photo.png',
  layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
  keyframes: {
    opacity: [
      { t: 0.5, value: 0, easing: 'linear' },
      { t: 2, value: 1, easing: 'linear' },
    ],
  },
};

const spec: VideoSpec = {
  id: 'p1',
  name: 'Demo',
  prompt: '',
  aspect: { width: 9, height: 16 },
  fps: 30,
  resolution: 1080,
  style: '3d',
  version: 3,
  shots: [],
  tracks: [{ id: 't1', name: 'Photos', hidden: false, clips: [clip] }],
};

function times(s: VideoSpec): number[] {
  return s.tracks[0]?.clips[0]?.keyframes?.opacity?.map((k) => k.t) ?? [];
}

describe('parseField', () => {
  it('has nothing to apply while the field is empty or not a number', () => {
    expect(parseField('')).toBeNull();
    expect(parseField('  ')).toBeNull();
    expect(parseField('abc')).toBeNull();
    expect(parseField('1.25')).toBe(1.25);
    expect(parseField('0')).toBe(0);
  });
});

describe('moveSelectedKeyframe', () => {
  it('moves the keyframe and selects it at its new time', () => {
    const moved = moveSelectedKeyframe(spec, clip, 'opacity', 0.5, '1.2');
    expect(moved?.t).toBe(1.2);
    expect(moved && times(moved.spec)).toEqual([1.2, 2]);
  });

  it('refuses a move onto another keyframe, so the selection stays on the one that did not move', () => {
    expect(moveSelectedKeyframe(spec, clip, 'opacity', 0.5, '2')).toBeNull();
  });

  it('applies nothing when the field is emptied (it used to jump the keyframe to 0)', () => {
    expect(moveSelectedKeyframe(spec, clip, 'opacity', 2, '')).toBeNull();
  });

  it('clamps the typed time to the clip', () => {
    expect(moveSelectedKeyframe(spec, clip, 'opacity', 2, '9')?.t).toBe(4);
  });
});
