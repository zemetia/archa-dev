import type { Clip, Transition, VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { transitionsAt, transitionStyle, transitionWindow } from './transitions';

const layout = { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 };

function makeClip(id: string, start: number, duration: number): Clip {
  return {
    id,
    kind: 'scene',
    name: id,
    start,
    duration,
    trimIn: 0,
    shotId: id,
    layout,
  };
}

function makeSpec(transitions: Transition[], hidden = false): VideoSpec {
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
    tracks: [
      {
        id: 'tr0',
        name: 'Scenes',
        hidden,
        clips: [makeClip('a', 0, 4), makeClip('b', 4, 4)],
      },
    ],
    transitions,
  };
}

function requireFirst<T>(items: readonly T[]): T {
  const first = items[0];
  if (!first) throw new Error('Expected at least one active transition');
  return first;
}

describe('transitions', () => {
  it('computes a centred transition window and rejects hidden tracks', () => {
    const tr: Transition = {
      id: 't1',
      from: 'a',
      to: 'b',
      kind: 'crossfade',
      duration: 1,
      easing: 'linear',
    };
    const win = transitionWindow(makeSpec([tr]), tr);
    expect(win?.cut).toBe(4);
    expect(win?.start).toBe(3.5);
    expect(win?.end).toBe(4.5);

    expect(transitionWindow(makeSpec([tr], true), tr)).toBeNull();
  });

  it('finds active transitions and maps styles for all transition kinds', () => {
    const makeTr = (kind: Transition['kind']): Transition => ({
      id: `t-${kind}`,
      from: 'a',
      to: 'b',
      kind,
      duration: 1,
      easing: 'linear',
    });

    const atCut = transitionsAt(makeSpec([makeTr('crossfade')]), 4);
    expect(atCut).toHaveLength(1);
    const fade = requireFirst(atCut);
    expect(fade.progress).toBeCloseTo(0.5);
    expect(transitionStyle(fade, 'from').opacity).toBe(1);
    expect(transitionStyle(fade, 'to').opacity).toBeCloseTo(0.5);

    const slideL = requireFirst(transitionsAt(makeSpec([makeTr('slideLeft')]), 3.75));
    expect(transitionStyle(slideL, 'from').offsetX).toBeCloseTo(-0.25);
    expect(transitionStyle(slideL, 'to').offsetX).toBeCloseTo(0.75);

    const slideR = requireFirst(transitionsAt(makeSpec([makeTr('slideRight')]), 3.75));
    expect(transitionStyle(slideR, 'from').offsetX).toBeCloseTo(0.25);
    expect(transitionStyle(slideR, 'to').offsetX).toBeCloseTo(-0.75);

    const wipeL = requireFirst(transitionsAt(makeSpec([makeTr('wipeLeft')]), 4));
    expect(transitionStyle(wipeL, 'to').reveal).toEqual({ x0: 0.5, x1: 1 });

    const wipeR = requireFirst(transitionsAt(makeSpec([makeTr('wipeRight')]), 4));
    expect(transitionStyle(wipeR, 'to').reveal).toEqual({ x0: 0, x1: 0.5 });

    expect(transitionsAt(makeSpec([makeTr('crossfade')]), 2)).toEqual([]);
  });
});
