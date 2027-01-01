import { describe, expect, it } from 'vitest';
import { IDENTITY_STYLE } from '../effects/style';
import { type Canvas2DLike, drawLayers } from './drawLayers';
import { FONT_STACK } from './geometry';

interface Call {
  op: string;
  args: unknown[];
}

function createFakeCtx(): { ctx: Canvas2DLike; calls: Call[] } {
  const calls: Call[] = [];
  const ctx: Canvas2DLike = {
    globalAlpha: 1,
    filter: 'none',
    font: '',
    fillStyle: '#000000',
    textAlign: 'start',
    textBaseline: 'alphabetic',
    save: () => calls.push({ op: 'save', args: [] }),
    restore: () => calls.push({ op: 'restore', args: [] }),
    beginPath: () => calls.push({ op: 'beginPath', args: [] }),
    rect: (x, y, w, h) => calls.push({ op: 'rect', args: [x, y, w, h] }),
    clip: () => calls.push({ op: 'clip', args: [] }),
    translate: (x, y) => calls.push({ op: 'translate', args: [x, y] }),
    rotate: (a) => calls.push({ op: 'rotate', args: [a] }),
    drawImage: (img, dx, dy, dw, dh) =>
      calls.push({ op: 'drawImage', args: [img, dx, dy, dw, dh] }),
    fillText: (text, x, y) => calls.push({ op: 'fillText', args: [text, x, y] }),
  };
  return { ctx, calls };
}

describe('drawLayers', () => {
  const frame = { width: 1000, height: 500 };

  it('draws a bitmap centred with save/restore, translate, rotate, and alpha', () => {
    const { ctx, calls } = createFakeCtx();
    const fakeBitmap = {} as CanvasImageSource;
    drawLayers(ctx, frame, [
      {
        kind: 'bitmap',
        source: fakeBitmap,
        natural: { width: 500, height: 500 },
        layout: { x: 0.5, y: 0.5, scale: 1, rotation: 90, opacity: 0.6 },
      },
    ]);
    expect(ctx.globalAlpha).toBe(0.6);
    expect(calls[0]).toEqual({ op: 'save', args: [] });
    expect(calls[1]).toEqual({ op: 'translate', args: [500, 250] });
    expect(calls[2]?.op).toBe('rotate');
    expect((calls[2]?.args[0] as number) ?? 0).toBeCloseTo(Math.PI / 2);
    expect(calls[3]).toEqual({ op: 'drawImage', args: [fakeBitmap, -250, -250, 500, 500] });
    expect(calls[4]).toEqual({ op: 'restore', args: [] });
  });

  it('draws multi-line text centred vertically and horizontally', () => {
    const { ctx, calls } = createFakeCtx();
    drawLayers(ctx, frame, [
      {
        kind: 'text',
        style: { content: 'Line 1\nLine 2', size: 0.1, color: '#ff0000', weight: 700 },
        layout: { x: 0.5, y: 0.2, scale: 1, rotation: 0, opacity: 0.8 },
      },
    ]);
    expect(ctx.font).toBe(`700 50px ${FONT_STACK}`);
    expect(ctx.fillStyle).toBe('#ff0000');
    expect(ctx.textAlign).toBe('center');
    expect(ctx.textBaseline).toBe('middle');
    expect(calls).toEqual([
      { op: 'save', args: [] },
      { op: 'translate', args: [500, 100] },
      { op: 'rotate', args: [0] },
      { op: 'fillText', args: ['Line 1', 0, -30] },
      { op: 'fillText', args: ['Line 2', 0, 30] },
      { op: 'restore', args: [] },
    ]);
  });

  it('skips invisible items', () => {
    const { ctx, calls } = createFakeCtx();
    drawLayers(ctx, frame, [
      {
        kind: 'text',
        style: { content: 'Hidden', size: 0.1, color: '#fff', weight: 400 },
        layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 0 },
      },
    ]);
    expect(calls).toEqual([]);
  });

  it('applies reveal clip before translate and sets filter inside save/restore', () => {
    const { ctx, calls } = createFakeCtx();
    const fakeBitmap = {} as CanvasImageSource;
    drawLayers(ctx, frame, [
      {
        kind: 'bitmap',
        source: fakeBitmap,
        natural: { width: 500, height: 500 },
        layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
        style: {
          ...IDENTITY_STYLE,
          blur: 0.4,
          reveal: { x0: 0.25, x1: 0.75 },
        },
      },
    ]);
    expect(ctx.filter).toBe('blur(10px)');
    expect(calls.slice(0, 5)).toEqual([
      { op: 'save', args: [] },
      { op: 'beginPath', args: [] },
      { op: 'rect', args: [250, 0, 500, 500] },
      { op: 'clip', args: [] },
      { op: 'translate', args: [500, 250] },
    ]);
  });

  it('reveals text progressively across lines and applies colorOverride', () => {
    const { ctx, calls } = createFakeCtx();
    drawLayers(ctx, frame, [
      {
        kind: 'text',
        style: { content: 'Hello\nWorld', size: 0.1, color: '#ffffff', weight: 700 },
        colorOverride: '#00ff00',
        layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
        layerStyle: { ...IDENTITY_STYLE, textReveal: 0.7 },
      },
    ]);
    expect(ctx.fillStyle).toBe('#00ff00');
    const textCalls = calls.filter((c) => c.op === 'fillText');
    expect(textCalls.map((c) => c.args[0])).toEqual(['Hello', 'Wo']);
  });
});
