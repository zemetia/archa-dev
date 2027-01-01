import type { Clip } from '@archa/bindings';
import type { Layer } from '../engine/clips/index';
import {
  type Canvas2DLike,
  type DrawItem,
  drawLayers,
  type PlannedLayer,
  type Size,
} from '../engine/compose/index';
import type { DecodedBitmap } from './layerAssets';

const JPEG_QUALITY = 0.95;

export interface FrameAssetResolver {
  getImage(assetPath: string): DecodedBitmap | null;
  getVideoFrame(clip: Clip, localT: number, fps: number): Promise<DecodedBitmap | null>;
}

export interface CompositorSurface {
  ctx: Canvas2DLike & {
    fillRect(x: number, y: number, w: number, h: number): void;
  };
  toJpeg(quality: number): Promise<ArrayBuffer>;
}

export interface CompositeDeps {
  createSurface?: (frame: Size) => CompositorSurface;
  decodeJpeg?: (bytes: ArrayBuffer) => Promise<DecodedBitmap>;
}

function defaultCreateSurface(frame: Size): CompositorSurface {
  if (typeof OffscreenCanvas !== 'undefined') {
    const canvas = new OffscreenCanvas(frame.width, frame.height);
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('Could not create OffscreenCanvas 2D context.');
    return {
      ctx,
      toJpeg: async (quality) => {
        const blob = await canvas.convertToBlob({ type: 'image/jpeg', quality });
        return blob.arrayBuffer();
      },
    };
  }
  const canvas = document.createElement('canvas');
  canvas.width = frame.width;
  canvas.height = frame.height;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('Could not create canvas 2D context.');
  return {
    ctx,
    toJpeg: (quality) =>
      new Promise<ArrayBuffer>((resolve, reject) => {
        canvas.toBlob(
          (blob) => {
            if (!blob) {
              reject(new Error('Failed to encode composited frame.'));
              return;
            }
            blob.arrayBuffer().then(resolve, reject);
          },
          'image/jpeg',
          quality,
        );
      }),
  };
}

async function defaultDecodeJpeg(bytes: ArrayBuffer): Promise<DecodedBitmap> {
  const bitmap = await createImageBitmap(new Blob([bytes], { type: 'image/jpeg' }));
  return {
    source: bitmap,
    natural: { width: bitmap.width, height: bitmap.height },
    close: () => bitmap.close(),
  };
}

/**
 * Resolves overlay `Layer`s to `DrawItem`s for a single frame using cached export assets.
 */
export async function resolveOverlayItems(
  layers: readonly Layer[],
  fps: number,
  assets: FrameAssetResolver,
): Promise<DrawItem[]> {
  const items: DrawItem[] = [];
  for (const layer of layers) {
    const { clip } = layer;
    if (clip.kind === 'image' && clip.assetPath) {
      const img = assets.getImage(clip.assetPath);
      if (img) {
        items.push({
          kind: 'bitmap',
          source: img.source,
          natural: img.natural,
          layout: clip.layout,
        });
      }
    } else if (clip.kind === 'video' && clip.assetPath) {
      const frame = await assets.getVideoFrame(clip, layer.localT, fps);
      if (frame) {
        items.push({
          kind: 'bitmap',
          source: frame.source,
          natural: frame.natural,
          layout: clip.layout,
        });
      }
    } else if (clip.kind === 'text' && clip.text) {
      items.push({ kind: 'text', style: clip.text, layout: clip.layout });
    }
  }
  return items;
}

/**
 * Resolves `PlannedLayer`s (with keyframed layout, text color, and evaluated style)
 * to `DrawItem`s for a single frame using cached export assets.
 */
export async function resolvePlannedItems(
  layers: readonly PlannedLayer[],
  fps: number,
  assets: FrameAssetResolver,
): Promise<DrawItem[]> {
  const items: DrawItem[] = [];
  for (const layer of layers) {
    const { clip } = layer;
    if (clip.kind === 'image' && clip.assetPath) {
      const img = assets.getImage(clip.assetPath);
      if (img) {
        items.push({
          kind: 'bitmap',
          source: img.source,
          natural: img.natural,
          layout: layer.layout,
          style: layer.style,
        });
      }
    } else if (clip.kind === 'video' && clip.assetPath) {
      const frame = await assets.getVideoFrame(clip, layer.sourceT, fps);
      if (frame) {
        items.push({
          kind: 'bitmap',
          source: frame.source,
          natural: frame.natural,
          layout: layer.layout,
          style: layer.style,
        });
      }
    } else if (clip.kind === 'text' && clip.text) {
      const textStyle =
        layer.textColor !== undefined ? { ...clip.text, color: layer.textColor } : clip.text;
      items.push({
        kind: 'text',
        style: textStyle,
        layout: layer.layout,
        layerStyle: layer.style,
      });
    }
  }
  return items;
}

/**
 * Composites a single export frame: base scene JPEG (or black) plus overlay layers.
 * When there are no overlay layers and a scene JPEG is provided, returns the bytes untouched.
 */
export async function compositeFrame(
  frame: Size,
  fps: number,
  sceneJpeg: ArrayBuffer | null,
  overlays: readonly Layer[],
  assets: FrameAssetResolver,
  deps: CompositeDeps = {},
): Promise<ArrayBuffer> {
  if (overlays.length === 0 && sceneJpeg !== null) {
    return sceneJpeg;
  }
  const surface = (deps.createSurface ?? defaultCreateSurface)(frame);
  const decodeJpeg = deps.decodeJpeg ?? defaultDecodeJpeg;

  if (sceneJpeg !== null) {
    const base = await decodeJpeg(sceneJpeg);
    try {
      surface.ctx.drawImage(base.source, 0, 0, frame.width, frame.height);
    } finally {
      base.close?.();
    }
  } else {
    surface.ctx.fillStyle = '#000000';
    surface.ctx.fillRect(0, 0, frame.width, frame.height);
  }

  const items = await resolveOverlayItems(overlays, fps, assets);
  drawLayers(surface.ctx, frame, items);
  return surface.toJpeg(JPEG_QUALITY);
}
