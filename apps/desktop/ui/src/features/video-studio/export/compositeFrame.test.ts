import type { Clip } from '@archa/bindings';
import { describe, expect, it, vi } from 'vitest';
import type { Layer } from '../engine/clips/index';
import { type CompositorSurface, compositeFrame, type FrameAssetResolver } from './compositeFrame';

function fakeSurface(output: ArrayBuffer): {
  surface: CompositorSurface;
  ops: string[];
} {
  const ops: string[] = [];
  const surface: CompositorSurface = {
    ctx: {
      globalAlpha: 1,
      font: '',
      fillStyle: '',
      textAlign: 'start',
      textBaseline: 'alphabetic',
      save: () => ops.push('save'),
      restore: () => ops.push('restore'),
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
