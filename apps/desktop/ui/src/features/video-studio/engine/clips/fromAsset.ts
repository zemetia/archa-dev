import type { AssetKind, Clip, ClipLayout } from '@archa/bindings';
import { DEFAULT_IMAGE_SECONDS, DEFAULT_TEXT_SECONDS } from './constants';
import { newId } from './ids';

const DEFAULT_LAYOUT: ClipLayout = {
  x: 0.5,
  y: 0.5,
  scale: 1,
  rotation: 0,
  opacity: 1,
};

const DEFAULT_MEDIA_SECONDS = 5;

function fileName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export interface AssetInput {
  path: string;
  kind: AssetKind | string;
  duration?: number | null;
  name?: string;
}

export function clipFromAsset(
  asset: AssetInput,
  start: number,
  used: ReadonlySet<string>,
): Clip | null {
  const name = asset.name?.trim() || fileName(asset.path);
  const layout: ClipLayout = { ...DEFAULT_LAYOUT };

  if (asset.kind === 'image' || asset.kind === 'svg') {
    return {
      id: newId('c-img', used),
      kind: 'image',
      name,
      start,
      duration: DEFAULT_IMAGE_SECONDS,
      trimIn: 0,
      assetPath: asset.path,
      layout,
    };
  }

  if (asset.kind === 'video' || asset.kind === 'audio') {
    const duration =
      asset.duration !== null && asset.duration !== undefined && asset.duration > 0
        ? asset.duration
        : DEFAULT_MEDIA_SECONDS;
    return {
      id: newId(asset.kind === 'video' ? 'c-vid' : 'c-aud', used),
      kind: asset.kind,
      name,
      start,
      duration,
      trimIn: 0,
      sourceDuration: duration,
      assetPath: asset.path,
      layout,
    };
  }

  return null;
}

export function makeTextClip(start: number, used: ReadonlySet<string>): Clip {
  return {
    id: newId('c-txt', used),
    kind: 'text',
    name: 'Title',
    start,
    duration: DEFAULT_TEXT_SECONDS,
    trimIn: 0,
    text: {
      content: 'Title',
      size: 0.08,
      color: '#ffffff',
      weight: 700,
    },
    layout: { ...DEFAULT_LAYOUT },
  };
}
