import type { Aspect, VideoSpec } from '@archa/bindings';
import { aspectLabel, aspectRatio, exportSize, type PixelSize } from './aspect';
import { totalFrames } from './clips/query';

/** Resolution bounds (pixels of the short side); mirrors `archa-video` `aspect.rs`. */
export const MIN_RESOLUTION = 240;
export const MAX_RESOLUTION = 2160;
export const DEFAULT_RESOLUTION = 1080;
export const FPS_OPTIONS: ReadonlyArray<number> = [24, 30, 60];

export interface ResolutionPreset {
  readonly label: string;
  readonly value: number;
}

/** Quality names use the SHORT side: 1080p is 1920x1080 for 16:9 and 1080x1920 for 9:16. */
export const RESOLUTION_PRESETS: ReadonlyArray<ResolutionPreset> = [
  { label: '480p', value: 480 },
  { label: '720p', value: 720 },
  { label: '1080p', value: 1080 },
  { label: '1440p', value: 1440 },
  { label: '4K', value: 2160 },
];

/** Pixel count above which rendering gets slow (above 1440p). */
export const HEAVY_PIXELS = 2560 * 1440;

export interface OutputSize extends PixelSize {
  /** True when the long side hit the 4096 cap and the frame was scaled down. */
  capped: boolean;
}

/** Final export size for a ratio + resolution, or null when unusable. */
export function outputSize(aspect: Aspect, resolution: number): OutputSize | null {
  const size = exportSize(aspect, resolution);
  if (!size) return null;
  const shortSide = Math.min(size.width, size.height);
  return { ...size, capped: shortSide < resolution - 1 };
}

/** Error text for a resolution, or null when valid. */
export function resolutionError(resolution: number): string | null {
  if (!Number.isInteger(resolution)) return 'Resolution must be a whole number';
  if (resolution < MIN_RESOLUTION || resolution > MAX_RESOLUTION) {
    return `Resolution must be ${MIN_RESOLUTION}–${MAX_RESOLUTION} px (short side)`;
  }
  return null;
}

/** Error text for a free-size edit, or null when valid. */
export function pixelError(value: number): string | null {
  if (!Number.isInteger(value)) return 'Enter a whole number of pixels';
  if (value < 64) return 'Minimum is 64 px';
  if (value > 4096) return 'Maximum is 4096 px';
  return null;
}

export interface FormatChange {
  aspect: Aspect;
  resolution: number;
}

const clampResolution = (n: number): number =>
  Math.min(MAX_RESOLUTION, Math.max(MIN_RESOLUTION, Math.round(n)));

/**
 * Applies a typed width or height.
 * Lock on: keeps the ratio and scales the resolution. Lock off: the new size defines the ratio.
 */
export function applyPixelEdit(
  current: FormatChange,
  edit: { axis: 'width' | 'height'; value: number },
  locked: boolean,
): FormatChange | null {
  if (pixelError(edit.value) !== null) return null;
  const size = exportSize(current.aspect, current.resolution);
  if (!size) return null;
  const width = edit.axis === 'width' ? edit.value : locked ? 0 : size.width;
  const height = edit.axis === 'height' ? edit.value : locked ? 0 : size.height;
  if (locked) {
    const ratio = aspectRatio(current.aspect);
    const w = edit.axis === 'width' ? edit.value : edit.value * ratio;
    const h = edit.axis === 'height' ? edit.value : edit.value / ratio;
    return { aspect: current.aspect, resolution: clampResolution(Math.min(w, h)) };
  }
  return { aspect: { width, height }, resolution: clampResolution(Math.min(width, height)) };
}

/** Index of the preset matching this ratio, or -1 for a custom ratio. */
export function matchPreset(aspect: Aspect, presets: ReadonlyArray<{ aspect: Aspect }>): number {
  const label = aspectLabel(aspect);
  return presets.findIndex((p) => aspectLabel(p.aspect) === label);
}

// Measured on the release build: 720p/150 frames 5.5 s, 1080p/300 frames 12.3 s, 4K/150 frames 23.5 s.
const MEGAPIXELS_PER_SECOND = 55;
const STARTUP_SECONDS = 2;
const GIF_SLOWDOWN = 1.25;
const MP4_MBIT_PER_MEGAPIXEL = 1.2;
const GIF_MBIT_PER_MEGAPIXEL = 40;

export interface ExportEstimate {
  size: OutputSize;
  fps: number;
  durationSeconds: number;
  frames: number;
  /** Estimated wall-clock seconds to render and encode. */
  seconds: number;
  /** Estimated file size in bytes. */
  bytes: number;
  heavy: boolean;
}

/** Rough export estimate; constants come from real measurements and vary with content. */
export function estimateExport(spec: VideoSpec, format: 'mp4' | 'gif'): ExportEstimate | null {
  const size = outputSize(spec.aspect, spec.resolution);
  if (!size) return null;
  const frames = totalFrames(spec);
  const durationSeconds = frames / spec.fps;
  const megapixels = (size.width * size.height) / 1_000_000;
  const seconds =
    STARTUP_SECONDS +
    ((frames * megapixels) / MEGAPIXELS_PER_SECOND) * (format === 'gif' ? GIF_SLOWDOWN : 1);
  const mbit =
    megapixels *
    durationSeconds *
    (format === 'gif' ? GIF_MBIT_PER_MEGAPIXEL : MP4_MBIT_PER_MEGAPIXEL);
  return {
    size,
    fps: spec.fps,
    durationSeconds,
    frames,
    seconds,
    bytes: (mbit * 1_000_000) / 8,
    heavy: size.width * size.height > HEAVY_PIXELS,
  };
}

export function formatBytes(bytes: number): string {
  if (bytes >= 1_000_000) return `${(bytes / 1_000_000).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(bytes / 1000))} KB`;
}

export function formatSeconds(seconds: number): string {
  if (seconds < 90) return `${Math.max(1, Math.round(seconds))} s`;
  return `${Math.round(seconds / 60)} min`;
}
