import { describe, expect, it } from 'vitest';
import { DEFAULT_IMAGE_SECONDS, DEFAULT_TEXT_SECONDS } from './constants';
import { clipFromAsset, makeTextClip } from './fromAsset';

describe('fromAsset', () => {
  it('builds image clips for image and svg assets', () => {
    const img = clipFromAsset({ path: 'images/hero.png', kind: 'image' }, 1, new Set());
    expect(img).toMatchObject({
      id: 'c-img-1',
      kind: 'image',
      name: 'hero.png',
      start: 1,
      duration: DEFAULT_IMAGE_SECONDS,
      trimIn: 0,
      assetPath: 'images/hero.png',
      layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
    });

    const svg = clipFromAsset({ path: 'icons\\logo.svg', kind: 'svg' }, 0, new Set(['c-img-1']));
    expect(svg).toMatchObject({ id: 'c-img-2', kind: 'image', name: 'logo.svg' });
  });

  it('builds video and audio clips with duration and sourceDuration', () => {
    const vid = clipFromAsset(
      { path: 'videos/intro.mp4', kind: 'video', duration: 7.5 },
      2,
      new Set(),
    );
    expect(vid).toMatchObject({
      id: 'c-vid-1',
      kind: 'video',
      name: 'intro.mp4',
      start: 2,
      duration: 7.5,
      sourceDuration: 7.5,
    });

    const aud = clipFromAsset({ path: 'audio/bgm.mp3', kind: 'audio' }, 0, new Set());
    expect(aud).toMatchObject({
      id: 'c-aud-1',
      kind: 'audio',
      duration: 5,
      sourceDuration: 5,
    });
  });

  it('returns null for unsupported asset kinds', () => {
    expect(clipFromAsset({ path: 'fonts/a.ttf', kind: 'font' }, 0, new Set())).toBeNull();
    expect(clipFromAsset({ path: 'models/x.glb', kind: 'model3d' }, 0, new Set())).toBeNull();
  });

  it('creates default text clip', () => {
    expect(makeTextClip(3, new Set())).toEqual({
      id: 'c-txt-1',
      kind: 'text',
      name: 'Title',
      start: 3,
      duration: DEFAULT_TEXT_SECONDS,
      trimIn: 0,
      text: { content: 'Title', size: 0.08, color: '#ffffff', weight: 700 },
      layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
    });
  });
});
