import type { Clip, VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { sanitizeAnimation } from './sanitize';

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

function makeSpec(clips: Clip[], transitions: VideoSpec['transitions'] = []): VideoSpec {
  return {
    id: 'v1',
    name: 'Test',
    prompt: '',
    aspect: { width: 16, height: 9 },
    resolution: 1080,
    fps: 30,
    style: '3d',
    shots: [],
    version: 3,
    tracks: [{ id: 't1', name: 'Main', hidden: false, clips }],
    ...(transitions && transitions.length > 0 ? { transitions } : {}),
  };
}

describe('sanitizeAnimation', () => {
  it('returns the exact same spec when already clean', () => {
    const spec = makeSpec(
      [
        makeClip('a', 0, 2, {
          keyframes: { opacity: [{ t: 0, value: 0, easing: 'linear' }] },
        }),
        makeClip('b', 2, 2),
      ],
      [{ id: 'tr-1', from: 'a', to: 'b', kind: 'crossfade', duration: 0.5, easing: 'linear' }],
    );

    expect(sanitizeAnimation(spec)).toBe(spec);
  });

  it('drops invalid properties and out-of-range keyframes, clamps tiny overshoot', () => {
    const spec = makeSpec([
      makeClip('a', 0, 2, {
        keyframes: {
          color: [{ t: 0, value: '#ffffff', easing: 'linear' }],
          'fx.missing.amount': [{ t: 0, value: 0.5, easing: 'linear' }],
          opacity: [
            { t: -0.1, value: 0, easing: 'linear' },
            { t: 1, value: 0.5, easing: 'linear' },
            { t: 2 + 5e-7, value: 1, easing: 'linear' },
            { t: 2.5, value: 0.8, easing: 'linear' },
          ],
        },
      }),
    ]);

    const clean = sanitizeAnimation(spec);
    expect(clean.tracks[0]?.clips[0]?.keyframes).toEqual({
      opacity: [
        { t: 1, value: 0.5, easing: 'linear' },
        { t: 2, value: 1, easing: 'linear' },
      ],
    });
    expect(sanitizeAnimation(clean)).toBe(clean);
  });

  it('drops invalid transitions and shrinks oversized ones', () => {
    const spec = makeSpec(
      [makeClip('a', 0, 0.4), makeClip('b', 0.4, 2), makeClip('c', 3, 1)],
      [
        { id: 'tr-1', from: 'a', to: 'b', kind: 'crossfade', duration: 1.0, easing: 'linear' },
        { id: 'tr-2', from: 'b', to: 'c', kind: 'slideLeft', duration: 0.5, easing: '' },
        { id: 'tr-3', from: 'missing', to: 'b', kind: 'wipeLeft', duration: 0.5, easing: '' },
      ],
    );

    const clean = sanitizeAnimation(spec);
    expect(clean.transitions).toEqual([
      { id: 'tr-1', from: 'a', to: 'b', kind: 'crossfade', duration: 0.4, easing: 'linear' },
    ]);
    expect(sanitizeAnimation(clean)).toBe(clean);
  });
});
