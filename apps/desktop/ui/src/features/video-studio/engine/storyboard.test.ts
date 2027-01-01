import type { Clip, Shot, VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { buildStoryboard } from './storyboard';

const layout = { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 };

function shot(id: string): Shot {
  return {
    id,
    title: `Shot ${id}`,
    description: `about ${id}`,
    duration: 3,
    camera: { preset: 'orbit', speed: 1, distance: 1, easing: 'easeInOut', extra: {} },
    params: [],
    assets: [],
  };
}

const sceneClip = (id: string, shotId: string, start: number): Clip => ({
  id,
  kind: 'scene',
  name: shotId,
  start,
  duration: 3,
  trimIn: 0,
  shotId,
  layout,
});

function spec(): VideoSpec {
  return {
    id: 'v',
    name: 'n',
    prompt: '',
    aspect: { width: 9, height: 16 },
    resolution: 1080,
    fps: 30,
    style: '3d',
    shots: [shot('a'), shot('b'), shot('unused')],
    version: 3,
    tracks: [
      {
        id: 't1',
        name: 'Scenes',
        hidden: false,
        clips: [sceneClip('c2', 'b', 3), sceneClip('c1', 'a', 0)],
      },
      {
        id: 't2',
        name: 'Overlay',
        hidden: false,
        clips: [
          {
            id: 'title',
            kind: 'text',
            name: 'Title',
            start: 0,
            duration: 2,
            trimIn: 0,
            text: { content: 'Hello', size: 0.1, color: '#fff', weight: 700 },
            layout,
            effects: [{ id: 'f', kind: 'textIn', variant: 'fade', easing: '', params: {} }],
            keyframes: {
              opacity: [
                { t: 0, value: 0, easing: 'linear' },
                { t: 1, value: 1, easing: 'linear' },
              ],
            },
          },
        ],
      },
    ],
    transitions: [{ id: 'tr', from: 'c1', to: 'c2', kind: 'crossfade', duration: 0.5, easing: '' }],
  };
}

describe('buildStoryboard', () => {
  it('lists clips in time order with what they show and do', () => {
    const { items } = buildStoryboard(spec());
    expect(items.map((i) => i.clipId)).toEqual(['c1', 'title', 'c2']);
    expect(items[0]).toMatchObject({ title: 'Shot a', detail: 'orbit', description: 'about a' });
    expect(items[1]).toMatchObject({ detail: 'Hello', effects: ['textIn'], keyframes: 2 });
    expect(items[2]?.transitionIn).toBe('crossfade');
  });

  it('reports shots no clip plays', () => {
    expect(buildStoryboard(spec()).unusedShots.map((s) => s.id)).toEqual(['unused']);
  });
});
