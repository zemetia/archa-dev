import { z } from 'zod';

/*
 * PDF export quality (blueprint RENDERING/05). Pure: shared by the renderer (dialog, size estimate)
 * and main (image plan). Vectors and text stay vector; only images and effect rasters are touched.
 * Sizes are CSS px (96 per inch) as laid out in the printed page.
 */

export const PDF_PRESETS = ['draft', 'standard', 'high', 'print'] as const;
export type PdfPreset = (typeof PDF_PRESETS)[number];

export const pdfSettingsSchema = z.object({
  /** Images above this resolution (at their size on the page) are downsampled to it. */
  imageDpi: z.number().int().min(36).max(1200),
  /** Downsample only when an image is more than this % above `imageDpi`. */
  downsampleAbove: z.number().int().min(0).max(200),
  /** auto: photos → JPEG, transparency / flat graphics → PNG. jpeg: every opaque image. lossless: all PNG. */
  imageFormat: z.enum(['auto', 'jpeg', 'lossless']),
  jpegQuality: z.number().int().min(1).max(100),
  /** Resolution of areas the PDF cannot hold as vector (blur, soft shadows). */
  effectDpi: z.number().int().min(36).max(600),
  color: z.enum(['rgb', 'gray']),
  pages: z.enum(['all', 'selection', 'range']),
  range: z.string().max(200),
  output: z.enum(['single', 'per-page']),
  stripMetadata: z.boolean(),
  links: z.boolean(),
});
export type PdfSettings = z.infer<typeof pdfSettingsSchema>;
type Quality = Pick<PdfSettings, 'imageDpi' | 'downsampleAbove' | 'imageFormat' | 'jpegQuality' | 'effectDpi'>;

export const PRESET_INFO: Record<PdfPreset, { label: string; hint: string; quality: Quality }> = {
  draft: { label: 'Draft', hint: 'Quick review, chat and WhatsApp', quality: { imageDpi: 72, downsampleAbove: 20, imageFormat: 'auto', jpegQuality: 60, effectDpi: 96 } },
  standard: { label: 'Standard', hint: 'Sharing with clients, on screen', quality: { imageDpi: 150, downsampleAbove: 20, imageFormat: 'auto', jpegQuality: 80, effectDpi: 150 } },
  high: { label: 'High', hint: 'Presentations and retina screens', quality: { imageDpi: 220, downsampleAbove: 20, imageFormat: 'auto', jpegQuality: 88, effectDpi: 220 } },
  print: { label: 'Print', hint: 'Printing; nothing below 300 dpi', quality: { imageDpi: 300, downsampleAbove: 20, imageFormat: 'auto', jpegQuality: 92, effectDpi: 300 } },
};

export const DEFAULT_PDF_SETTINGS: PdfSettings = {
  ...PRESET_INFO.standard.quality, color: 'rgb', pages: 'selection', range: '', output: 'single', stripMetadata: true, links: true,
};

export const withPreset = (s: PdfSettings, p: PdfPreset): PdfSettings => ({ ...s, ...PRESET_INFO[p].quality, color: 'rgb', stripMetadata: true, links: true });

/** The preset these settings match, or 'custom' once anything under Advanced differs from it. */
export function presetOf(s: PdfSettings): PdfPreset | 'custom' {
  if (s.color !== 'rgb' || !s.stripMetadata || !s.links) return 'custom';
  const hit = PDF_PRESETS.find((p) => (Object.keys(PRESET_INFO[p].quality) as Array<keyof Quality>).every((k) => PRESET_INFO[p].quality[k] === s[k]));
  return hit ?? 'custom';
}

// --- Image plan -------------------------------------------------------------------------------

export type Rect = { x: number; y: number; w: number; h: number };
export type Size = { w: number; h: number };
/** How the picture fills its box (CSS object-fit / background-size). */
export type ImageFit = 'cover' | 'contain' | 'fill';
/** One place an image is shown: box and visible part in CSS px (box-local), anchor as 0–1 fractions. */
export type ImageUsage = { box: Size; natural: Size; fit: ImageFit; anchor?: { x: number; y: number }; visible?: Rect };
export type ImagePlan = {
  /** Source pixels to keep. */
  crop: Rect;
  /** Encoded pixel size. */
  out: Size;
  /** Where the kept pixels land, box-local CSS px. */
  dest: Rect;
  downsampled: boolean;
  /** Share of the source area thrown away by the crop (0–1). */
  cropped: number;
  /** Resolution the source had on the page. */
  sourceDpi: number;
};

/** Where the whole picture is drawn inside its box (it may overflow the box with `cover`). */
export function drawnRect(fit: ImageFit, box: Size, natural: Size, anchor = { x: 0.5, y: 0.5 }): Rect {
  if (fit === 'fill') return { x: 0, y: 0, w: box.w, h: box.h };
  const k = fit === 'cover' ? Math.max(box.w / natural.w, box.h / natural.h) : Math.min(box.w / natural.w, box.h / natural.h);
  const w = natural.w * k, h = natural.h * k;
  return { x: (box.w - w) * anchor.x + 0, y: (box.h - h) * anchor.y + 0, w, h }; // + 0: no -0
}

export function intersect(a: Rect, b: Rect): Rect | null {
  const x = Math.max(a.x, b.x), y = Math.max(a.y, b.y);
  const w = Math.min(a.x + a.w, b.x + b.w) - x, h = Math.min(a.y + a.h, b.y + b.h) - y;
  return w > 0.01 && h > 0.01 ? { x, y, w, h } : null;
}

/**
 * Crop to what is visible (outside the box, outside clipping frames) and downsample to `dpi` when the
 * picture is more than `abovePct` % sharper than that. Null when nothing of it is visible.
 */
export function planImage(u: ImageUsage, dpi: number, abovePct: number): ImagePlan | null {
  const drawn = drawnRect(u.fit, u.box, u.natural, u.anchor);
  const boxRect = { x: 0, y: 0, ...u.box };
  const seen = intersect(drawn, u.visible ? intersect(boxRect, u.visible) ?? { x: 0, y: 0, w: 0, h: 0 } : boxRect);
  if (!seen) return null;
  const sx = u.natural.w / drawn.w, sy = u.natural.h / drawn.h;
  const crop = { x: (seen.x - drawn.x) * sx, y: (seen.y - drawn.y) * sy, w: seen.w * sx, h: seen.h * sy };
  const want = { w: (seen.w / 96) * dpi, h: (seen.h / 96) * dpi };
  const downsampled = crop.w > want.w * (1 + abovePct / 100) || crop.h > want.h * (1 + abovePct / 100);
  const out = downsampled
    ? { w: Math.max(1, Math.round(Math.min(crop.w, want.w))), h: Math.max(1, Math.round(Math.min(crop.h, want.h))) }
    : { w: Math.max(1, Math.round(crop.w)), h: Math.max(1, Math.round(crop.h)) };
  return { crop, out, dest: seen, downsampled, cropped: 1 - (crop.w * crop.h) / (u.natural.w * u.natural.h), sourceDpi: (crop.w / seen.w) * 96 };
}

export type PixelStats = { hasAlpha: boolean; /** distinct colours / sampled pixels, 0–1 */ colorRatio: number };
/** `jpeg-masked`: a transparent photo as a JPEG plus a small PNG alpha mask (CSS mask-image). */
export type EncodeFormat = 'jpeg' | 'png' | 'jpeg-masked';

/**
 * JPEG for photos, PNG for flat graphics (few distinct colours) and for anything when lossless is
 * forced. A transparent photo becomes JPEG + alpha mask when its element can carry a mask (`maskable`:
 * the image is all it paints), else PNG.
 */
export function chooseFormat(stats: PixelStats, mode: PdfSettings['imageFormat'], maskable = false): EncodeFormat {
  if (mode === 'lossless') return 'png';
  const photo = mode === 'jpeg' || stats.colorRatio >= 0.25;
  if (stats.hasAlpha) return photo && maskable ? 'jpeg-masked' : 'png';
  return photo ? 'jpeg' : 'png';
}

/**
 * A flat graphic is tried as PNG and as JPEG: PNG stays unless it is more than this many times the
 * JPEG (busy graphics such as maps). Lower qualities lean harder toward the small file.
 */
export const graphicPngLimit = (jpegQuality: number) => (jpegQuality < 70 ? 1.5 : jpegQuality < 85 ? 6 : 10);

/** Reuse the source file untouched (no generation loss, no encode time) when re-encoding would not shrink it. */
export function keepsOriginal(plan: ImagePlan, sourceMime: string, format: EncodeFormat, color: PdfSettings['color']): boolean {
  const same = (sourceMime === 'image/jpeg' && format === 'jpeg') || (sourceMime === 'image/png' && format === 'png');
  return same && color === 'rgb' && !plan.downsampled && plan.cropped < 0.1;
}

// --- Pages -----------------------------------------------------------------------------------

/** "1-3, 5" → zero-based indexes in order, without repeats; a string message when it does not parse. */
export function parsePageRange(text: string, count: number): number[] | string {
  const out: number[] = [];
  for (const part of text.split(',').map((p) => p.trim()).filter(Boolean)) {
    const m = /^(\d+)(?:\s*-\s*(\d+))?$/.exec(part);
    if (!m) return `"${part}" is not a page or range`;
    const a = Number(m[1]), b = m[2] ? Number(m[2]) : a;
    if (a < 1 || b < 1 || a > count || b > count) return `Pages go from 1 to ${count}`;
    for (let i = Math.min(a, b); i <= Math.max(a, b); i++) if (!out.includes(i - 1)) out.push(i - 1);
  }
  return out.length ? out : 'Type pages like 1-3, 5';
}

// --- Size estimate ---------------------------------------------------------------------------

/** One image as the host sees it before printing (no decode): enough to estimate the file. */
export type EstimateImage = ImageUsage & { key: string; mime: string; bytes: number; alpha: boolean };
export type EstimateInput = { images: EstimateImage[]; /** text, vectors, fonts */ baseBytes: number; /** effect areas, CSS px² */ effectArea: number };

/** JPEG bytes per pixel for photos by quality, calibrated on real exports (RENDERING/05). */
const JPEG_BPP: Array<[number, number]> = [[1, 0.03], [40, 0.09], [60, 0.13], [80, 0.2], [88, 0.27], [92, 0.35], [100, 1]];
export function jpegBytesPerPixel(q: number): number {
  for (let i = 1; i < JPEG_BPP.length; i++) {
    const [q1, b1] = JPEG_BPP[i]!, [q0, b0] = JPEG_BPP[i - 1]!;
    if (q <= q1) return b0 + ((b1 - b0) * (q - q0)) / (q1 - q0);
  }
  return 1;
}
const PNG_ALPHA_BPP = 1.6, PNG_PHOTO_BPP = 2.4, MASK_BPP = 0.05, EFFECT_BPP = 0.12;

/** Fast estimate of the PDF size: each distinct image variant once, plus text/vectors and effect rasters. */
export function estimatePdfBytes(input: EstimateInput, s: PdfSettings): number {
  const seen = new Set<string>();
  let total = input.baseBytes;
  for (const im of input.images) {
    const plan = planImage(im, s.imageDpi, s.downsampleAbove);
    if (!plan) continue;
    const variant = `${im.key}|${plan.out.w}x${plan.out.h}|${Math.round(plan.crop.x)},${Math.round(plan.crop.y)}`;
    if (seen.has(variant)) continue;
    seen.add(variant);
    const format: EncodeFormat = im.mime === 'image/svg+xml' ? 'png' : chooseFormat({ hasAlpha: im.alpha, colorRatio: 1 }, s.imageFormat, true);
    const px = plan.out.w * plan.out.h;
    const jpeg = jpegBytesPerPixel(s.jpegQuality) * (s.color === 'gray' ? 0.75 : 1);
    if (im.mime === 'image/svg+xml') total += im.bytes;
    else if (keepsOriginal(plan, im.mime, format, s.color)) total += im.mime === 'image/png' ? im.bytes * 1.3 : im.bytes; // the printer re-deflates PNGs
    else total += px * (format === 'jpeg' ? jpeg : format === 'jpeg-masked' ? jpeg + MASK_BPP : im.alpha ? PNG_ALPHA_BPP : PNG_PHOTO_BPP);
  }
  total += input.effectArea * (s.effectDpi / 96) ** 2 * EFFECT_BPP;
  return Math.round(total);
}

/** A friendly heads-up when the chosen settings make a heavy file; null when fine. */
export function sizeWarning(bytes: number, s: PdfSettings): string | null {
  const mb = (bytes / 1e6).toFixed(bytes > 10e6 ? 0 : 1);
  if (s.imageFormat === 'lossless' && bytes > 15e6) return `Lossless images make this about ${mb} MB. Auto format keeps photos sharp at a fraction of the size.`;
  if (bytes > 40e6) return `This will be about ${mb} MB — heavy to send and slow to open. Standard is usually plenty on screen.`;
  return null;
}

export const formatBytes = (n: number) => (n >= 1e6 ? `${(n / 1e6).toFixed(n >= 1e7 ? 0 : 1)} MB` : `${Math.max(1, Math.round(n / 1e3))} KB`);
