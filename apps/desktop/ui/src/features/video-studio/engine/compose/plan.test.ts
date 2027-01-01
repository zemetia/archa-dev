import type { Clip, Shot, VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { IDENTITY_STYLE } from '../effects/style';
import { planFrame, sceneNeedsSnapshot } from './plan';

const defaultLayout = { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 };

function makeShot(id: string): Shot {
  return {
    id,
    title: id,
    description: '',
    duration: 4,
    camera: { preset: 'static', speed: 1, distance: 1, easing: 'linear', extra: {} },
    params: [],
    assets: [],
  };
}

function makeSpec(withTransition: boolean): VideoSpec {
  return {
    id: 'v1',
    name: 'Test',
    prompt: '',
    aspect: { width: 16, height: 9 },
    resolution: 1080,
    fps: 30,
    style: '3d',
    shots: [makeShot('s1'), makeShot('s2')],
    version: 3,
    tracks: [
      {
        id: 't0',
        name: 'Scenes',
        hidden: false,
        clips: [
          {
            id: 'c1',
            kind: 'scene',
            name: 'S1',
            start: 0,
            duration: 4,
            trimIn: 0,
            shotId: 's1',
            layout: defaultLayout,
          },
          {
            id: 'c2',
            kind: 'scene',
            name: 'S2',
            start: 4,
            duration: 4,
            trimIn: 1,
            shotId: 's2',
            layout: defaultLayout,
          },
        ],
      },
      {
        id: 't1',
        name: 'Overlays',
        hidden: false,
        clips: [
          {
            id: 'txt1',
            kind: 'text',
            name: 'Title',
            start: 1,
            duration: 4,
            trimIn: 0,
            text: { content: 'Hello', size: 0.1, color: '#ffffff', weight: 700 },
            layout: defaultLayout,
            effects: [
              {
                id: 'f1',
                kind: 'fadeIn',
                variant: '',
                easing: '',
                params: { duration: 1 },
              },
            ],
          },
        ],
      },
      {
        id: 't2',
        name: 'Hidden',
        hidden: true,
        clips: [
          {
            id: 'hid1',
            kind: 'image',
            name: 'Hidden',
            start: 0,
            duration: 8,
            trimIn: 0,
            assetPath: 'images/h.png',
            layout: defaultLayout,
          },
        ],
      },
    ],
    transitions: withTransition
      ? [
          {
            id: 'tr1',
            from: 'c1',
            to: 'c2',
            kind: 'crossfade',
            duration: 1,
            easing: 'linear',
          },
        ]
      : [],
  };
}

describe('planFrame', () => {
  it('plans a single scene and active overlay without transitions', () => {
    const plan = planFrame(makeSpec(false), 1.5);
    expect(plan.scenes).toHaveLength(1);
    expect(plan.scenes[0]?.clip.id).toBe('c1');
    expect(plan.scenes[0]?.sourceT).toBeCloseTo(1.5);
    expect(sceneNeedsSnapshot(plan.scenes[0] as (typeof plan.scenes)[0], plan)).toBe(false);

    expect(plan.overlays).toHaveLength(1);
    expect(plan.overlays[0]?.clip.id).toBe('txt1');
    expect(plan.overlays[0]?.clipT).toBeCloseTo(0.5);
    expect(plan.overlays[0]?.style.opacity).toBeCloseTo(0.5);
    expect(plan.overlays[0]?.textColor).toBe('#ffffff');
  });

  it('includes both scenes [from, to] during a centred transition with clamped times', () => {
    const plan = planFrame(makeSpec(true), 3.75);
    expect(plan.scenes.map((s) => s.clip.id)).toEqual(['c1', 'c2']);
    const [from, to] = plan.scenes;
    expect(from?.sourceT).toBeCloseTo(3.75);
    expect(to?.clipT).toBe(0);
    expect(to?.sourceT).toBe(1); // trimIn
    expect(to?.style.opacity).toBeCloseTo(0.25);
    if (from && to) {
      expect(sceneNeedsSnapshot(from, plan)).toBe(true);
      expect(sceneNeedsSnapshot(to, plan)).toBe(true);
    }
  });

  it('keeps a scene drawn during the half of a transition to a non-scene clip', () => {
    const spec = makeSpec(false);
    const image = {
      id: 'img',
      kind: 'image' as const,
      name: 'Photo',
      start: 4,
      duration: 3,
      trimIn: 0,
      assetPath: 'images/p.png',
      layout: defaultLayout,
    };
    const track = spec.tracks[0];
    if (!track) throw new Error('expected track');
    track.clips = [track.clips[0] as (typeof track.clips)[0], image];
    spec.transitions = [
      { id: 'tr1', from: 'c1', to: 'img', kind: 'crossfade', duration: 1, easing: 'linear' },
    ];
    const after = planFrame(spec, 4.25); // past the end of c1, still inside the transition
    expect(after.scenes.map((s) => s.clip.id)).toEqual(['c1']);
    expect(after.scenes[0]?.clipT).toBe(4); // last frame held
    expect(after.overlays.map((o) => o.clip.id)).toContain('img');
    expect(after.overlays.find((o) => o.clip.id === 'img')?.style.opacity).toBeCloseTo(0.75);
    expect(planFrame(spec, 4.6).scenes).toHaveLength(0); // transition over: no scene under the photo
  });

  it('draws the incoming scene for the first half of a transition from a non-scene clip', () => {
    const spec = makeSpec(false);
    const image = {
      id: 'img',
      kind: 'image' as const,
      name: 'Photo',
      start: 0,
      duration: 4,
      trimIn: 0,
      assetPath: 'images/p.png',
      layout: defaultLayout,
    };
    const scene = { ...makeSpec(false).tracks[0]?.clips[1], start: 4 } as Clip;
    const track = spec.tracks[0];
    if (!track) throw new Error('expected track');
    track.clips = [image, scene];
    spec.transitions = [
      { id: 'tr1', from: 'img', to: 'c2', kind: 'crossfade', duration: 1, easing: 'linear' },
    ];
    const before = planFrame(spec, 3.75);
    expect(before.scenes.map((s) => s.clip.id)).toEqual(['c2']);
    expect(before.scenes[0]?.sourceT).toBe(1); // first frame held
  });

  it('flags sceneNeedsSnapshot for non-identity style or non-default layout', () => {
    const plan = planFrame(makeSpec(false), 1);
    const base = plan.scenes[0];
    if (!base) throw new Error('expected scene');
    expect(sceneNeedsSnapshot({ ...base, style: { ...IDENTITY_STYLE, blur: 0.2 } }, plan)).toBe(
      true,
    );
    expect(sceneNeedsSnapshot({ ...base, layout: { ...defaultLayout, x: 0.4 } }, plan)).toBe(true);
  });
});
