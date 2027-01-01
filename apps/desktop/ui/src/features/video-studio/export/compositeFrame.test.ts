import type { Clip } from '@archa/bindings';
import { describe, expect, it, vi } from 'vitest';
import type { Layer } from '../engine/clips/index';
import type { PlannedLayer } from '../engine/compose/index';
import { IDENTITY_STYLE } from '../engine/effects/style';
import {
  type CompositorSurface,
  compositeFrame,
  type FrameAssetResolver,
  resolvePlannedItems,
} from './compositeFrame';

function fakeSurface(output: ArrayBuffer): {
  surface: CompositorSurface;
  ops: string[];
} {
  const ops: string[] = [];
  const surface: CompositorSurface = {
    ctx: {
      globalAlpha: 1,
      filter: 'none',
      font: '',
      fillStyle: '',
      textAlign: 'start',
      textBaseline: 'alphabetic',
      save: () => ops.push('save'),
      restore: () => ops.push('restore'),
      beginPath: () => ops.push('beginPath'),
      rect: () => ops.push('rect'),
      clip: () => ops.push('clip'),
      translate: () => ops.push('translate'),
      rotate: () => ops.push('rotate'),
      drawImage: (_img, dx, dy, dw, dh) => ops.push(`drawImage:${dx},${dy},${dw},${dh}`),
      fillText: (text) => ops.push(`fillText:${text}`),
      fillRect: (x, y, w, h) => ops.push(`fillRect:${x},${y},${w},${h}`),
    },
    toJpeg: async () => output,
  };
  return { surface, ops };
}

const emptyAssets: FrameAssetResolver = {
  getImage: () => null,
  getVideoFrame: async () => null,
};

const textClip: Clip = {
  id: 't1',
  kind: 'text',
  name: 'Title',
  start: 0,
  duration: 2,
  trimIn: 0,
  text: { content: 'Hi', size: 0.1, color: '#ffffff', weight: 700 },
  layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
};

describe('compositeFrame', () => {
  it('returns scene JPEG bytes untouched when there are no overlays', async () => {
    const raw = new ArrayBuffer(8);
    const createSurface = vi.fn();
    const out = await compositeFrame({ width: 640, height: 360 }, 30, raw, [], emptyAssets, {
      createSurface,
    });
    expect(out).toBe(raw);
    expect(createSurface).not.toHaveBeenCalled();
  });

  it('fills black and draws text when there is no scene', async () => {
    const encoded = new ArrayBuffer(12);
    const { surface, ops } = fakeSurface(encoded);
    const layer: Layer = { clip: textClip, trackIndex: 1, localT: 0.5 };
    const out = await compositeFrame({ width: 640, height: 360 }, 30, null, [layer], emptyAssets, {
      createSurface: () => surface,
    });
    expect(out).toBe(encoded);
    expect(ops).toContain('fillRect:0,0,640,360');
    expect(ops).toContain('fillText:Hi');
  });

  it('draws base scene bitmap and closes it before drawing overlays', async () => {
    const encoded = new ArrayBuffer(16);
    const { surface, ops } = fakeSurface(encoded);
    const close = vi.fn();
    const layer: Layer = { clip: textClip, trackIndex: 1, localT: 0.5 };
    const out = await compositeFrame(
      { width: 640, height: 360 },
      30,
      new ArrayBuffer(4),
      [layer],
      emptyAssets,
      {
        createSurface: () => surface,
        decodeJpeg: async () => ({
          source: {} as CanvasImageSource,
          natural: { width: 640, height: 360 },
          close,
        }),
      },
    );
    expect(out).toBe(encoded);
    expect(ops[0]).toBe('drawImage:0,0,640,360');
    expect(ops).toContain('fillText:Hi');
    expect(close).toHaveBeenCalledOnce();
  });
});

describe('resolvePlannedItems', () => {
  it('uses planned layout, textColor, style, and sourceT for video frames', async () => {
    const imgSource = {} as CanvasImageSource;
    const vidSource = {} as CanvasImageSource;
    const getVideoFrame = vi.fn(async () => ({
      source: vidSource,
      natural: { width: 100, height: 100 },
    }));
    const assets: FrameAssetResolver = {
      getImage: (path) =>
        path === 'images/a.png'
          ? { source: imgSource, natural: { width: 200, height: 100 } }
          : null,
      getVideoFrame,
    };

    const layout = { x: 0.3, y: 0.4, scale: 1.5, rotation: 10, opacity: 0.8 };
    const style = { ...IDENTITY_STYLE, blur: 0.2 };
    const videoClip: Clip = {
      id: 'v1',
      kind: 'video',
      name: 'Vid',
      start: 0,
      duration: 5,
      trimIn: 2,
      assetPath: 'videos/v.mp4',
      layout: textClip.layout,
    };
    const imgClip: Clip = {
      id: 'i1',
      kind: 'image',
      name: 'Img',
      start: 0,
      duration: 3,
      trimIn: 0,
      assetPath: 'images/a.png',
      layout: textClip.layout,
    };
    const layers: PlannedLayer[] = [
      {
        clip: imgClip,
        trackIndex: 1,
        sourceT: 0.5,
        clipT: 0.5,
        layout,
        params: {},
        style,
      },
      {
        clip: videoClip,
        trackIndex: 2,
        sourceT: 3.5,
        clipT: 1.5,
        layout,
        params: {},
        style,
      },
      {
        clip: textClip,
        trackIndex: 3,
        sourceT: 0.5,
        clipT: 0.5,
        layout,
        textColor: '#00ff00',
        params: {},
        style,
      },
    ];

    const items = await resolvePlannedItems(layers, 30, assets);
    expect(getVideoFrame).toHaveBeenCalledWith(videoClip, 3.5, 30);
    expect(items).toEqual([
      {
        kind: 'bitmap',
        source: imgSource,
        natural: { width: 200, height: 100 },
        layout,
        style,
      },
      {
        kind: 'bitmap',
        source: vidSource,
        natural: { width: 100, height: 100 },
        layout,
        style,
      },
      {
        kind: 'text',
        style: { ...textClip.text, color: '#00ff00' },
        layout,
        layerStyle: style,
      },
    ]);
  });
});
