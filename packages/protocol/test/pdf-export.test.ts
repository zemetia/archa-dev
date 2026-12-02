import { describe, expect, it } from 'vitest';
import {
  chooseFormat, DEFAULT_PDF_SETTINGS, drawnRect, estimatePdfBytes, graphicPngLimit, keepsOriginal, parsePageRange, planImage, presetOf, sizeWarning, withPreset,
  type EstimateImage,
} from '../src/pdf-export';

/* PDF export quality (blueprint RENDERING/05): downsample + crop plan, format choice, presets, estimate. */

describe('planImage — downsample to the size on the page', () => {
  it('downsamples a photo far sharper than the target to exactly the target dpi', () => {
    // 4032×3024 shown at 400×300 CSS px (≈ 4.17 in wide) → 150 dpi wants 625×469.
    const p = planImage({ box: { w: 400, h: 300 }, natural: { w: 4032, h: 3024 }, fit: 'cover' }, 150, 20)!;
    expect(p.downsampled).toBe(true);
    expect(p.out).toEqual({ w: 625, h: 469 });
    expect(Math.round(p.sourceDpi)).toBe(968);
  });

  it('leaves an image alone when it is within the threshold above the target', () => {
    const p = planImage({ box: { w: 400, h: 300 }, natural: { w: 700, h: 525 }, fit: 'fill' }, 150, 20)!; // 168 dpi < 150 × 1.2
    expect(p.downsampled).toBe(false);
    expect(p.out).toEqual({ w: 700, h: 525 });
    expect(planImage({ box: { w: 400, h: 300 }, natural: { w: 800, h: 600 }, fit: 'fill' }, 150, 20)!.downsampled).toBe(true); // 192 dpi
  });

  it('never upsamples a small image', () => {
    const p = planImage({ box: { w: 1000, h: 500 }, natural: { w: 300, h: 150 }, fit: 'fill' }, 300, 0)!;
    expect(p.out).toEqual({ w: 300, h: 150 });
    expect(p.downsampled).toBe(false);
  });

  it('crops what cover pushes outside the box', () => {
    // A 2:1 picture in a square box keeps its middle half.
    const p = planImage({ box: { w: 100, h: 100 }, natural: { w: 2000, h: 1000 }, fit: 'cover' }, 96, 0)!;
    expect(p.crop).toEqual({ x: 500, y: 0, w: 1000, h: 1000 });
    expect(p.cropped).toBeCloseTo(0.5);
    expect(p.dest).toEqual({ x: 0, y: 0, w: 100, h: 100 });
    expect(p.out).toEqual({ w: 100, h: 100 });
  });

  it('honours the anchor and contain letterboxing', () => {
    expect(drawnRect('cover', { w: 100, h: 100 }, { w: 200, h: 100 }, { x: 0, y: 0.5 })).toEqual({ x: 0, y: 0, w: 200, h: 100 });
    expect(drawnRect('contain', { w: 100, h: 100 }, { w: 200, h: 100 })).toEqual({ x: 0, y: 25, w: 100, h: 50 });
  });

  it('crops parts hidden by a clipping frame, and returns null when nothing shows', () => {
    const p = planImage({ box: { w: 200, h: 100 }, natural: { w: 2000, h: 1000 }, fit: 'fill', visible: { x: 100, y: 0, w: 300, h: 100 } }, 96, 0)!;
    expect(p.dest).toEqual({ x: 100, y: 0, w: 100, h: 100 });
    expect(p.crop).toEqual({ x: 1000, y: 0, w: 1000, h: 1000 });
    expect(planImage({ box: { w: 200, h: 100 }, natural: { w: 20, h: 10 }, fit: 'fill', visible: { x: 300, y: 0, w: 10, h: 10 } }, 96, 0)).toBeNull();
  });
});

describe('chooseFormat', () => {
  const photo = { hasAlpha: false, colorRatio: 0.8 }, flat = { hasAlpha: false, colorRatio: 0.05 }, cutout = { hasAlpha: true, colorRatio: 0.7 };
  it('auto: photos JPEG, flat graphics PNG, transparent photos JPEG + mask only where a mask is safe', () => {
    expect(chooseFormat(photo, 'auto')).toBe('jpeg');
    expect(chooseFormat(flat, 'auto')).toBe('png');
    expect(chooseFormat(cutout, 'auto', true)).toBe('jpeg-masked');
    expect(chooseFormat(cutout, 'auto', false)).toBe('png');
    expect(chooseFormat({ hasAlpha: true, colorRatio: 0.05 }, 'auto', true)).toBe('png'); // transparent logo
  });
  it('forced modes', () => {
    expect(chooseFormat(flat, 'jpeg')).toBe('jpeg');
    expect(chooseFormat({ hasAlpha: true, colorRatio: 0.05 }, 'jpeg', true)).toBe('jpeg-masked');
    expect(chooseFormat(photo, 'lossless')).toBe('png');
    expect(chooseFormat(cutout, 'lossless', true)).toBe('png');
  });
  it('lower qualities give busy graphics up to JPEG sooner', () => {
    expect(graphicPngLimit(60)).toBeLessThan(graphicPngLimit(80));
    expect(graphicPngLimit(80)).toBeLessThan(graphicPngLimit(92));
  });
  it('keeps the original file only when re-encoding would not shrink it', () => {
    const untouched = planImage({ box: { w: 400, h: 300 }, natural: { w: 600, h: 450 }, fit: 'fill' }, 150, 20)!;
    const smaller = planImage({ box: { w: 400, h: 300 }, natural: { w: 4000, h: 3000 }, fit: 'fill' }, 150, 20)!;
    expect(keepsOriginal(untouched, 'image/jpeg', 'jpeg', 'rgb')).toBe(true);
    expect(keepsOriginal(untouched, 'image/png', 'jpeg', 'rgb')).toBe(false); // PNG photo → JPEG
    expect(keepsOriginal(untouched, 'image/jpeg', 'jpeg', 'gray')).toBe(false);
    expect(keepsOriginal(smaller, 'image/jpeg', 'jpeg', 'rgb')).toBe(false);
  });
});

describe('presets', () => {
  it('Standard is the default; editing anything under Advanced makes it Custom', () => {
    expect(presetOf(DEFAULT_PDF_SETTINGS)).toBe('standard');
    expect(presetOf(withPreset(DEFAULT_PDF_SETTINGS, 'print'))).toBe('print');
    expect(presetOf({ ...DEFAULT_PDF_SETTINGS, jpegQuality: 81 })).toBe('custom');
    expect(presetOf({ ...DEFAULT_PDF_SETTINGS, color: 'gray' })).toBe('custom');
    expect(presetOf({ ...DEFAULT_PDF_SETTINGS, pages: 'all', output: 'per-page' })).toBe('standard'); // not quality
  });
});

describe('parsePageRange', () => {
  it('reads pages and ranges in order without repeats', () => {
    expect(parsePageRange('1-3, 5', 6)).toEqual([0, 1, 2, 4]);
    expect(parsePageRange('4-2,3', 6)).toEqual([1, 2, 3]);
  });
  it('explains bad input', () => {
    expect(parsePageRange('7', 6)).toBe('Pages go from 1 to 6');
    expect(parsePageRange('a', 6)).toMatch(/not a page/);
    expect(parsePageRange('', 6)).toMatch(/Type pages/);
  });
});

describe('estimatePdfBytes', () => {
  const img = (key: string, w = 4032, h = 3024): EstimateImage => ({ key, box: { w: 400, h: 300 }, natural: { w, h }, fit: 'cover', mime: 'image/png', bytes: 20e6, alpha: false });
  const input = { images: [img('a'), img('a'), img('b')], baseBytes: 100_000, effectArea: 0 };
  it('counts an image used twice once (dedup)', () => {
    const one = estimatePdfBytes({ ...input, images: [img('a')] }, DEFAULT_PDF_SETTINGS);
    const two = estimatePdfBytes(input, DEFAULT_PDF_SETTINGS);
    expect(two - 100_000).toBeCloseTo(2 * (one - 100_000), -2);
  });
  it('grows with the preset and warns about heavy settings', () => {
    const sizes = (['draft', 'standard', 'high', 'print'] as const).map((p) => estimatePdfBytes(input, withPreset(DEFAULT_PDF_SETTINGS, p)));
    expect([...sizes].sort((x, y) => x - y)).toEqual(sizes);
    const lossless = { ...withPreset(DEFAULT_PDF_SETTINGS, 'print'), imageFormat: 'lossless' as const };
    const big = estimatePdfBytes({ ...input, images: Array.from({ length: 12 }, (_, i) => img(String(i))) }, lossless);
    expect(sizeWarning(big, lossless)).toMatch(/Lossless/);
    expect(sizeWarning(3e6, DEFAULT_PDF_SETTINGS)).toBeNull();
  });
});
