import type { Clip, ClipFrames, VideoSpec } from '@archa/bindings';
import { extractClipFrames, readClipFrame, readLibraryFile } from '../api/videoApi';
import { type Size, videoFrameIndex } from '../engine/compose/index';

export interface DecodedBitmap {
  source: CanvasImageSource;
  natural: Size;
  close?: () => void;
}

export interface LayerAssetsDeps {
  readFile: (path: string) => Promise<ArrayBuffer>;
  extractFrames: (
    assetPath: string,
    start: number,
    fps: number,
    count: number,
    maxSide: number,
  ) => Promise<ClipFrames>;
  readFrame: (key: string, index: number) => Promise<ArrayBuffer>;
  decodeBitmap: (bytes: ArrayBuffer, path: string) => Promise<DecodedBitmap>;
}

const MAX_CACHED_VIDEO_FRAMES = 8;

function isSvgPath(path: string): boolean {
  return path.toLowerCase().endsWith('.svg');
}

function defaultDecodeBitmap(bytes: ArrayBuffer, path: string): Promise<DecodedBitmap> {
  if (isSvgPath(path)) {
    const url = URL.createObjectURL(new Blob([bytes], { type: 'image/svg+xml' }));
    const img = new Image();
    img.src = url;
    return img
      .decode()
      .then(() => ({
        source: img,
        natural: {
          width: img.naturalWidth || 1,
          height: img.naturalHeight || 1,
        },
        close: () => URL.revokeObjectURL(url),
      }))
      .catch((err: unknown) => {
        URL.revokeObjectURL(url);
        throw err;
      });
  }
  const blob = new Blob([bytes]);
  return createImageBitmap(blob).then((bitmap) => ({
    source: bitmap,
    natural: { width: bitmap.width, height: bitmap.height },
    close: () => bitmap.close(),
  }));
}

const DEFAULT_DEPS: LayerAssetsDeps = {
  readFile: readLibraryFile,
  extractFrames: extractClipFrames,
  readFrame: readClipFrame,
  decodeBitmap: defaultDecodeBitmap,
};

function videoExtractKey(clip: Clip): string {
  return `${clip.assetPath ?? ''}|${clip.trimIn}|${clip.duration}`;
}

/**
 * Caches decoded image bitmaps and FFmpeg-extracted video frame sets for one export run.
 * Disposing closes all cached `ImageBitmap`s and revokes SVG object URLs.
 */
export class LayerAssets {
  private readonly images = new Map<string, DecodedBitmap>();
  private readonly videoSets = new Map<string, ClipFrames>();
  private readonly videoFrames = new Map<string, DecodedBitmap>();
  private readonly deps: LayerAssetsDeps;

  constructor(deps: Partial<LayerAssetsDeps> = {}) {
    this.deps = { ...DEFAULT_DEPS, ...deps };
  }

  /**
   * Preloads all image assets and extracts frame sets for all distinct video clips on visible tracks.
   */
  async prepare(spec: VideoSpec, frame: Size): Promise<void> {
    const maxSide = Math.max(frame.width, frame.height);
    for (const track of spec.tracks) {
      if (track.hidden) continue;
      for (const clip of track.clips) {
        if (clip.kind === 'image' && clip.assetPath) {
          if (!this.images.has(clip.assetPath)) {
            const bytes = await this.deps.readFile(clip.assetPath);
            const decoded = await this.deps.decodeBitmap(bytes, clip.assetPath);
            this.images.set(clip.assetPath, decoded);
          }
        } else if (clip.kind === 'video' && clip.assetPath) {
          const key = videoExtractKey(clip);
          if (!this.videoSets.has(key)) {
            const count = Math.ceil(clip.duration * spec.fps) + 1;
            try {
              const frames = await this.deps.extractFrames(
                clip.assetPath,
                clip.trimIn,
                spec.fps,
                count,
                maxSide,
              );
              this.videoSets.set(key, frames);
            } catch (err) {
              const label = clip.name || clip.assetPath;
              const detail = err instanceof Error ? err.message : String(err);
              throw new Error(`Failed to extract frames for video clip "${label}": ${detail}`);
            }
          }
        }
      }
    }
  }

  getImage(assetPath: string): DecodedBitmap | null {
    return this.images.get(assetPath) ?? null;
  }

  async getVideoFrame(clip: Clip, localT: number, fps: number): Promise<DecodedBitmap | null> {
    const set = this.videoSets.get(videoExtractKey(clip));
    if (!set || set.count <= 0) return null;
    const index = videoFrameIndex(localT, clip.trimIn, fps, set.count);
    const cacheKey = `${set.key}:${index}`;
    const existing = this.videoFrames.get(cacheKey);
    if (existing) {
      // Refresh LRU order.
      this.videoFrames.delete(cacheKey);
      this.videoFrames.set(cacheKey, existing);
      return existing;
    }
    const bytes = await this.deps.readFrame(set.key, index);
    const decoded = await this.deps.decodeBitmap(bytes, 'frame.jpg');
    this.videoFrames.set(cacheKey, decoded);
    while (this.videoFrames.size > MAX_CACHED_VIDEO_FRAMES) {
      const oldestKey = this.videoFrames.keys().next().value;
      if (oldestKey === undefined) break;
      const oldest = this.videoFrames.get(oldestKey);
      this.videoFrames.delete(oldestKey);
      oldest?.close?.();
    }
    return decoded;
  }

  dispose(): void {
    for (const img of this.images.values()) img.close?.();
    this.images.clear();
    for (const frame of this.videoFrames.values()) frame.close?.();
    this.videoFrames.clear();
    this.videoSets.clear();
  }
}
