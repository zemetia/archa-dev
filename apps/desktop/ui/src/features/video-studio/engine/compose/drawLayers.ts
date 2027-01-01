import type { ClipLayout, TextStyle } from '@archa/bindings';
import { layerBox, type Size, textLayout } from './geometry';

export type DrawItem =
  | {
      kind: 'bitmap';
      source: CanvasImageSource;
      natural: Size;
      layout: ClipLayout;
    }
  | {
      kind: 'text';
      style: TextStyle;
      layout: ClipLayout;
    };

/**
 * Minimal subset of `CanvasRenderingContext2D` / `OffscreenCanvasRenderingContext2D`
 * needed to draw overlay layers. Used so unit tests can pass a recording fake.
 */
export interface Canvas2DLike {
  globalAlpha: number;
  font: string;
  fillStyle: string | CanvasGradient | CanvasPattern;
  textAlign: CanvasTextAlign;
  textBaseline: CanvasTextBaseline;
  save(): void;
  restore(): void;
  translate(x: number, y: number): void;
  rotate(angle: number): void;
  drawImage(image: CanvasImageSource, dx: number, dy: number, dw: number, dh: number): void;
  fillText(text: string, x: number, y: number): void;
}

/**
 * Draws overlay layers in order (bottom track first) onto a 2D canvas context.
 * Preview and export share this function so both render identically.
 */
export function drawLayers(ctx: Canvas2DLike, frame: Size, items: readonly DrawItem[]): void {
  for (const item of items) {
    if (item.kind === 'bitmap') {
      const box = layerBox(item.layout, item.natural, frame);
      if (box.width <= 0 || box.height <= 0 || box.opacity <= 0) continue;
      ctx.save();
      ctx.globalAlpha = box.opacity;
      ctx.translate(box.cx, box.cy);
      ctx.rotate(box.rotationRad);
      ctx.drawImage(item.source, -box.width / 2, -box.height / 2, box.width, box.height);
      ctx.restore();
      continue;
    }

    const tl = textLayout(item.style, item.layout, frame);
    if (tl.opacity <= 0 || tl.fontPx <= 0 || tl.lines.length === 0) continue;
    ctx.save();
    ctx.globalAlpha = tl.opacity;
    ctx.translate(tl.cx, tl.cy);
    ctx.rotate(tl.rotationRad);
    ctx.font = tl.font;
    ctx.fillStyle = tl.color;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    const startY = -((tl.lines.length - 1) * tl.lineHeight) / 2;
    for (let i = 0; i < tl.lines.length; i += 1) {
      ctx.fillText(tl.lines[i] ?? '', 0, startY + i * tl.lineHeight);
    }
    ctx.restore();
  }
}
