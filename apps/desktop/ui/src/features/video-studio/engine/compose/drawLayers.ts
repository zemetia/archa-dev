import type { ClipLayout, TextStyle } from '@archa/bindings';
import type { LayerStyle } from '../effects/style';
import {
  filterString,
  layerBox,
  revealTextLines,
  type Size,
  styledLayout,
  textLayout,
} from './geometry';

export type DrawItem =
  | {
      kind: 'bitmap';
      source: CanvasImageSource;
      natural: Size;
      layout: ClipLayout;
      style?: LayerStyle;
    }
  | {
      kind: 'text';
      style: TextStyle;
      layout: ClipLayout;
      layerStyle?: LayerStyle;
      colorOverride?: string;
    };

/**
 * Minimal subset of `CanvasRenderingContext2D` / `OffscreenCanvasRenderingContext2D`
 * needed to draw overlay layers. Used so unit tests can pass a recording fake.
 */
export interface Canvas2DLike {
  globalAlpha: number;
  filter: string;
  font: string;
  fillStyle: string | CanvasGradient | CanvasPattern;
  textAlign: CanvasTextAlign;
  textBaseline: CanvasTextBaseline;
  save(): void;
  restore(): void;
  beginPath(): void;
  rect(x: number, y: number, w: number, h: number): void;
  clip(): void;
  translate(x: number, y: number): void;
  rotate(angle: number): void;
  drawImage(image: CanvasImageSource, dx: number, dy: number, dw: number, dh: number): void;
  fillText(text: string, x: number, y: number): void;
}

function applyRevealClip(ctx: Canvas2DLike, frame: Size, style: LayerStyle | undefined): boolean {
  const reveal = style?.reveal;
  if (!reveal) return true;
  const width = (reveal.x1 - reveal.x0) * frame.width;
  if (width <= 0) return false;
  ctx.beginPath();
  ctx.rect(reveal.x0 * frame.width, 0, width, frame.height);
  ctx.clip();
  return true;
}

/**
 * Draws overlay layers in order (bottom track first) onto a 2D canvas context.
 * Preview and export share this function so both render identically.
 */
export function drawLayers(ctx: Canvas2DLike, frame: Size, items: readonly DrawItem[]): void {
  for (const item of items) {
    if (item.kind === 'bitmap') {
      const box = layerBox(styledLayout(item.layout, item.style), item.natural, frame);
      if (box.width <= 0 || box.height <= 0 || box.opacity <= 0) continue;
      if (item.style?.reveal && item.style.reveal.x1 <= item.style.reveal.x0) continue;
      ctx.save();
      if (!applyRevealClip(ctx, frame, item.style)) {
        ctx.restore();
        continue;
      }
      ctx.globalAlpha = box.opacity;
      const filter = filterString(item.style, frame);
      if (filter !== 'none') ctx.filter = filter;
      ctx.translate(box.cx, box.cy);
      ctx.rotate(box.rotationRad);
      ctx.drawImage(item.source, -box.width / 2, -box.height / 2, box.width, box.height);
      ctx.restore();
      continue;
    }

    const effectiveTextStyle =
      item.colorOverride !== undefined ? { ...item.style, color: item.colorOverride } : item.style;
    const tl = textLayout(effectiveTextStyle, styledLayout(item.layout, item.layerStyle), frame);
    const reveal = item.layerStyle?.textReveal ?? 1;
    const lines = reveal < 1 ? revealTextLines(tl.lines, reveal) : tl.lines;
    if (tl.opacity <= 0 || tl.fontPx <= 0 || lines.length === 0) continue;
    if (item.layerStyle?.reveal && item.layerStyle.reveal.x1 <= item.layerStyle.reveal.x0) continue;
    ctx.save();
    if (!applyRevealClip(ctx, frame, item.layerStyle)) {
      ctx.restore();
      continue;
    }
    ctx.globalAlpha = tl.opacity;
    const filter = filterString(item.layerStyle, frame);
    if (filter !== 'none') ctx.filter = filter;
    ctx.translate(tl.cx, tl.cy);
    ctx.rotate(tl.rotationRad);
    ctx.font = tl.font;
    ctx.fillStyle = tl.color;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    const startY = -((tl.lines.length - 1) * tl.lineHeight) / 2;
    for (let i = 0; i < lines.length; i += 1) {
      ctx.fillText(lines[i] ?? '', 0, startY + i * tl.lineHeight);
    }
    ctx.restore();
  }
}
