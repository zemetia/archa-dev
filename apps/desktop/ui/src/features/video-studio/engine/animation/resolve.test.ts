import type { Clip } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { resolveClip } from './resolve';

const baseLayout = { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 };

describe('resolveClip', () => {
  it('resolves static layout, text color, and empty params/effects', () => {
    const clip: Clip = {
      id: 'c1',
      kind: 'text',
      name: 'Title',
      start: 2,
      duration: 4,
      trimIn: 0,
      text: { content: 'Hi', size: 0.1, color: '#112233', weight: 700 },
      layout: baseLayout,
    };
    const res = resolveClip(clip, 1);
    expect(res.layout).toEqual(baseLayout);
    expect(res.textColor).toBe('#112233');
    expect(res.params).toEqual({});
    expect(res.effects).toEqual([]);
  });

  it('evaluates keyframes clamped to 0..duration and clamps opacity/scale', () => {
    const clip: Clip = {
      id: 'c2',
      kind: 'scene',
      name: 'Scene',
      start: 0,
      duration: 4,
      trimIn: 0,
      shotId: 's1',
      layout: baseLayout,
      keyframes: {
        x: [
          { t: 0, value: 0.2, easing: 'linear' },
          { t: 4, value: 0.8, easing: 'linear' },
        ],
        opacity: [
          { t: 0, value: -0.5, easing: 'linear' },
          { t: 4, value: 1.5, easing: 'linear' },
        ],
        scale: [
          { t: 0, value: 0, easing: 'linear' },
          { t: 4, value: 2, easing: 'linear' },
        ],
        'param.speed': [
          { t: 0, value: 1, easing: 'linear' },
          { t: 4, value: 5, easing: 'linear' },
        ],
      },
    };

    const start = resolveClip(clip, -2);
    expect(start.layout.x).toBeCloseTo(0.2);
    expect(start.layout.opacity).toBe(0);
    expect(start.layout.scale).toBeGreaterThan(0);
    expect(start.params).toEqual({ speed: 1 });

    const end = resolveClip(clip, 10);
    expect(end.layout.x).toBeCloseTo(0.8);
    expect(end.layout.opacity).toBe(1);
    expect(end.layout.scale).toBe(2);
    expect(end.params).toEqual({ speed: 5 });
    expect(end.textColor).toBeUndefined();
  });

  it('merges effect defaults, static overrides, and keyframe overrides clamped to catalog', () => {
    const clip: Clip = {
      id: 'c3',
      kind: 'image',
      name: 'Img',
      start: 0,
      duration: 2,
      trimIn: 0,
      assetPath: 'images/a.png',
      layout: baseLayout,
      effects: [
        {
          id: 'cg1',
          kind: 'colorGrade',
          variant: '',
          easing: '',
          params: { brightness: 1.5, contrast: 99 },
        },
      ],
      keyframes: {
        'fx.cg1.brightness': [
          { t: 0, value: 0.5, easing: 'linear' },
          { t: 2, value: 2.5, easing: 'linear' },
        ],
      },
    };
    const res = resolveClip(clip, 1);
    expect(res.effects).toHaveLength(1);
    expect(res.effects[0]?.params).toEqual({
      brightness: 1.5,
      contrast: 3, // clamped to catalog max 3
      saturation: 1, // catalog default
    });
  });
});
