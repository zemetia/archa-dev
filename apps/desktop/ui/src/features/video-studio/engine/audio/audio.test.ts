import type { Clip, VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { clipGain, gainCurve, isAudible, planAudio } from './plan';
import { needsResync, planPreviewAudio } from './preview';
import { simplifyCurve } from './simplify';

const layout = { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 };

function audio(over: Partial<Clip> = {}): Clip {
  return {
    id: 'a1',
    kind: 'audio',
    name: 'Music',
    start: 1,
    duration: 4,
    trimIn: 2,
    assetPath: 'audio/song.mp3',
    layout,
    ...over,
  };
}

function spec(clips: Clip[], hidden = false): VideoSpec {
  return {
    id: 'v',
    name: 'n',
    prompt: '',
    aspect: { width: 16, height: 9 },
    resolution: 1080,
    fps: 30,
    style: '3d',
    shots: [],
    version: 3,
    tracks: [{ id: 't1', name: 'Audio', hidden, clips }],
    transitions: [],
  };
}

describe('clipGain', () => {
  it('is the static volume without keyframes or fades', () => {
    expect(clipGain(audio({ volume: 0.5 }), 1)).toBeCloseTo(0.5);
    expect(clipGain(audio(), 1)).toBeCloseTo(1);
  });

  it('follows volume keyframes', () => {
    const clip = audio({
      keyframes: {
        volume: [
          { t: 0, value: 0, easing: 'linear' },
          { t: 4, value: 1, easing: 'linear' },
        ],
      },
    });
    expect(clipGain(clip, 2)).toBeCloseTo(0.5);
  });

  it('multiplies fade in and fade out', () => {
    const clip = audio({
      effects: [
        { id: 'fi', kind: 'fadeIn', variant: '', easing: '', params: { duration: 1 } },
        { id: 'fo', kind: 'fadeOut', variant: '', easing: '', params: { duration: 1 } },
      ],
    });
    expect(clipGain(clip, 0.5)).toBeCloseTo(0.5);
    expect(clipGain(clip, 2)).toBeCloseTo(1);
    expect(clipGain(clip, 3.75)).toBeCloseTo(0.25);
  });
});

describe('gainCurve', () => {
  it('keeps a flat level as two points', () => {
    expect(gainCurve(audio({ volume: 0.8 }))).toEqual([
      [0, 0.8],
      [4, 0.8],
    ]);
  });

  it('describes a fade in and out with four points', () => {
    const curve = gainCurve(
      audio({
        effects: [
          { id: 'fi', kind: 'fadeIn', variant: '', easing: '', params: { duration: 1 } },
          { id: 'fo', kind: 'fadeOut', variant: '', easing: '', params: { duration: 1 } },
        ],
      }),
    );
    expect(curve).toHaveLength(4);
    expect(curve[0]).toEqual([0, 0]);
    expect(curve[3]?.[1]).toBeCloseTo(0, 1);
  });
});

describe('planAudio', () => {
  it('lists audible clips with trim and start', () => {
    const plan = planAudio(spec([audio()]));
    expect(plan).toHaveLength(1);
    expect(plan[0]).toMatchObject({ path: 'audio/song.mp3', start: 1, duration: 4, trimIn: 2 });
  });

  it('skips muted clips, hidden tracks and pictures', () => {
    expect(planAudio(spec([audio({ muted: true })]))).toHaveLength(0);
    expect(planAudio(spec([audio()], true))).toHaveLength(0);
    expect(isAudible(audio({ kind: 'image' }))).toBe(false);
  });

  it('includes a video clip with its own sound unless muted', () => {
    const video = audio({ kind: 'video', assetPath: 'video/a.mp4' });
    expect(planAudio(spec([video]))).toHaveLength(1);
    expect(planAudio(spec([{ ...video, muted: true }]))).toHaveLength(0);
  });
});

describe('planPreviewAudio', () => {
  it('maps the playhead to a position inside the file', () => {
    const s = spec([audio({ volume: 0.5 })]);
    expect(planPreviewAudio(s, 0.5)).toHaveLength(0);
    const [voice] = planPreviewAudio(s, 2);
    expect(voice?.sourceT).toBeCloseTo(3); // trimIn 2 + (2 - start 1)
    expect(voice?.gain).toBeCloseTo(0.5);
    expect(planPreviewAudio(s, 5)).toHaveLength(0); // the end is exclusive
  });

  it('asks for a resync only beyond the tolerance', () => {
    const [voice] = planPreviewAudio(spec([audio()]), 2);
    if (!voice) throw new Error('expected a voice');
    expect(needsResync(3.1, voice)).toBe(false);
    expect(needsResync(3.6, voice)).toBe(true);
  });
});

describe('simplifyCurve', () => {
  it('drops collinear points and keeps the bends', () => {
    const out = simplifyCurve(
      [
        [0, 0],
        [1, 0.5],
        [2, 1],
        [3, 1],
      ],
      0.01,
    );
    expect(out).toEqual([
      [0, 0],
      [2, 1],
      [3, 1],
    ]);
  });
});
