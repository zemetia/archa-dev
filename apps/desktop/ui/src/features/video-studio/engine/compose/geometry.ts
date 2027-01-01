import type { ClipLayout, TextStyle } from '@archa/bindings';

export interface Size {
  width: number;
  height: number;
}

export interface LayerBox {
  cx: number;
  cy: number;
  width: number;
  height: number;
  rotationRad: number;
  opacity: number;
}

export interface TextLayout {
  fontPx: number;
  font: string;
  cx: number;
  cy: number;
  lines: string[];
  lineHeight: number;
  color: string;
  opacity: number;
  rotationRad: number;
}

export const FONT_STACK = 'Inter, system-ui, sans-serif';
export const TEXT_LINE_HEIGHT_FACTOR = 1.2;

function clampUnit(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(1, value));
}

function degToRad(deg: number): number {
  return Number.isFinite(deg) ? (deg * Math.PI) / 180 : 0;
}

/**
 * Computes the size that fits `natural` inside `frame` while preserving aspect ratio (contain).
 */
export function containSize(natural: Size, frame: Size): Size {
  if (
    !Number.isFinite(natural.width) ||
    !Number.isFinite(natural.height) ||
    !Number.isFinite(frame.width) ||
    !Number.isFinite(frame.height) ||
    natural.width <= 0 ||
    natural.height <= 0 ||
    frame.width <= 0 ||
    frame.height <= 0
  ) {
    return { width: 0, height: 0 };
  }
  const scale = Math.min(frame.width / natural.width, frame.height / natural.height);
  return {
    width: natural.width * scale,
    height: natural.height * scale,
  };
}

/**
 * Computes the pixel-space placement box for a bitmap layer from its normalized `ClipLayout`.
 */
export function layerBox(layout: ClipLayout, natural: Size, frame: Size): LayerBox {
  const contained = containSize(natural, frame);
  const scale = Number.isFinite(layout.scale) && layout.scale > 0 ? layout.scale : 0;
  return {
    cx: layout.x * frame.width,
    cy: layout.y * frame.height,
    width: contained.width * scale,
    height: contained.height * scale,
    rotationRad: degToRad(layout.rotation),
    opacity: clampUnit(layout.opacity),
  };
}

/**
 * Computes the pixel-space font, lines, and placement for a text layer.
 */
export function textLayout(style: TextStyle, layout: ClipLayout, frame: Size): TextLayout {
  const scale = Number.isFinite(layout.scale) && layout.scale > 0 ? layout.scale : 0;
  const size = Number.isFinite(style.size) && style.size > 0 ? style.size : 0;
  const fontPx = size * frame.height * scale;
  const lines = style.content.split('\n');
  return {
    fontPx,
    font: `${style.weight} ${fontPx}px ${FONT_STACK}`,
    cx: layout.x * frame.width,
    cy: layout.y * frame.height,
    lines,
    lineHeight: fontPx * TEXT_LINE_HEIGHT_FACTOR,
    color: style.color,
    opacity: clampUnit(layout.opacity),
    rotationRad: degToRad(layout.rotation),
  };
}

/**
 * Maps a clip's `localT` to a deterministic extracted frame index in `[0, count - 1]`.
 */
export function videoFrameIndex(
  localT: number,
  trimIn: number,
  fps: number,
  count: number,
): number {
  if (!Number.isFinite(count) || count <= 0) return 0;
  const maxIndex = Math.max(0, Math.floor(count) - 1);
  if (!Number.isFinite(localT) || !Number.isFinite(trimIn) || !Number.isFinite(fps)) {
    return 0;
  }
  const raw = Math.round((localT - trimIn) * fps);
  if (raw <= 0) return 0;
  if (raw >= maxIndex) return maxIndex;
  return raw;
}
