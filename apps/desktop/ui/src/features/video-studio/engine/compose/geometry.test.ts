import type { ClipLayout, TextStyle } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { IDENTITY_STYLE } from '../effects/style';
import {
  containSize,
  FONT_STACK,
  filterString,
  layerBox,
  revealTextLines,
  styledLayout,
  textLayout,
  videoFrameIndex,
} from './geometry';

const frame = { width: 1920, height: 1080 };
const baseLayout: ClipLayout = { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 };

describe('containSize', () => {
  it('fits a wider source to the frame width', () => {
    expect(containSize({ width: 2000, height: 500 }, frame)).toEqual({ width: 1920, height: 480 });
  });

  it('fits a taller source to the frame height', () => {
    expect(containSize({ width: 500, height: 1000 }, frame)).toEqual({ width: 540, height: 1080 });
  });

  it('returns zero size for non-positive dimensions', () => {
    expect(containSize({ width: 0, height: 100 }, frame)).toEqual({ width: 0, height: 0 });
    expect(containSize({ width: 100, height: 100 }, { width: 0, height: 1080 })).toEqual({
      width: 0,
      height: 0,
    });
  });
});

describe('layerBox', () => {
  it('places, scales, rotates, and clamps opacity in frame pixels', () => {
    const layout: ClipLayout = { x: 0.25, y: 0.75, scale: 2, rotation: 90, opacity: 1.5 };
    const box = layerBox(layout, { width: 1000, height: 1000 }, frame);
    expect(box.cx).toBe(480);
    expect(box.cy).toBe(810);
    expect(box.width).toBe(2160);
    expect(box.height).toBe(2160);
    expect(box.rotationRad).toBeCloseTo(Math.PI / 2);
    expect(box.opacity).toBe(1);
  });

  it('clamps negative opacity to 0', () => {
    expect(
      layerBox({ ...baseLayout, opacity: -0.2 }, { width: 100, height: 100 }, frame).opacity,
    ).toBe(0);
  });
});

describe('textLayout', () => {
  it('computes font string, multi-line split, and centre position', () => {
    const style: TextStyle = { content: 'Hello\nWorld', size: 0.1, color: '#ffffff', weight: 700 };
    const tl = textLayout(style, { ...baseLayout, scale: 1.5, rotation: 45 }, frame);
    expect(tl.fontPx).toBeCloseTo(162);
    expect(tl.font).toBe(`700 ${tl.fontPx}px ${FONT_STACK}`);
    expect(tl.lines).toEqual(['Hello', 'World']);
    expect(tl.lineHeight).toBeCloseTo(162 * 1.2);
    expect(tl.cx).toBe(960);
    expect(tl.cy).toBe(540);
    expect(tl.color).toBe('#ffffff');
    expect(tl.rotationRad).toBeCloseTo(Math.PI / 4);
  });
});

describe('videoFrameIndex', () => {
  it('maps localT relative to trimIn at fps', () => {
    expect(videoFrameIndex(1.0, 1.0, 30, 60)).toBe(0);
    expect(videoFrameIndex(1.5, 1.0, 30, 60)).toBe(15);
    expect(videoFrameIndex(1.033, 1.0, 30, 60)).toBe(1);
  });

  it('clamps to [0, count - 1]', () => {
    expect(videoFrameIndex(0.2, 1.0, 30, 60)).toBe(0);
    expect(videoFrameIndex(10.0, 1.0, 30, 60)).toBe(59);
  });

  it('returns 0 when count is zero or negative', () => {
    expect(videoFrameIndex(1.5, 1.0, 30, 0)).toBe(0);
    expect(videoFrameIndex(1.5, 1.0, 30, -3)).toBe(0);
  });
});

describe('styledLayout', () => {
  it('returns the original layout when style is omitted', () => {
    expect(styledLayout(baseLayout)).toBe(baseLayout);
  });

  it('applies offsets, scale multiplier, rotation delta, and opacity multiplier', () => {
    const out = styledLayout(baseLayout, {
      ...IDENTITY_STYLE,
      offsetX: 0.1,
      offsetY: -0.2,
      scale: 2,
      rotation: 30,
      opacity: 0.5,
    });
    expect(out).toEqual({ x: 0.6, y: 0.3, scale: 2, rotation: 30, opacity: 0.5 });
  });
});

describe('filterString', () => {
  it('returns none for identity or undefined style', () => {
    expect(filterString(undefined, frame)).toBe('none');
    expect(filterString(IDENTITY_STYLE, frame)).toBe('none');
  });

  it('formats only non-identity filters in the canonical order', () => {
    const out = filterString(
      {
        ...IDENTITY_STYLE,
        blur: 0.2,
        brightness: 1.25,
        contrast: 0.8,
        saturation: 1.5,
      },
      frame,
    );
    // 0.2 * 0.05 * 1080 = 10.8px
    expect(out).toBe('blur(10.8px) brightness(1.25) contrast(0.8) saturate(1.5)');
  });
});

describe('revealTextLines', () => {
  it('slices characters across lines using ceil', () => {
    expect(revealTextLines(['Hello', 'World'], 0)).toEqual([]);
    expect(revealTextLines(['Hello', 'World'], 0.5)).toEqual(['Hello']);
    expect(revealTextLines(['Hello', 'World'], 0.7)).toEqual(['Hello', 'Wo']);
    expect(revealTextLines(['Hello', 'World'], 1)).toEqual(['Hello', 'World']);
  });
});
