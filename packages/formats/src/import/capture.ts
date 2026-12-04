import type { NodeInput } from '@archa/schema';
import { importSvg } from './svg';

/*
 * Captured web page → canvas layers (blueprint BROWSER/05 → Import). The input is the layout tree the
 * capture window measured (every visible box with its page position and computed paint); the output is
 * one absolutely placed frame tree in canvas units, 1 CSS px = 1 unit. Pure: no DOM, no files — the host
 * maps image URLs to downloaded files before it inserts the tree.
 */

export type CapturePaint =
  | { type: 'solid'; color: string }
  | { type: 'linear-gradient' | 'radial-gradient'; angle?: number; stops: Array<{ color: string; position: number }> }
  | { type: 'image'; src: string; fit?: 'crop' | 'fit' | 'fill' };
export type CaptureEffect = { type: 'drop-shadow' | 'inner-shadow'; x: number; y: number; blur: number; color: string } | { type: 'background-blur'; radius: number };
type Rect = { x: number; y: number; w: number; h: number };
export type CaptureSpan = { start: number; end: number; color?: string; fontWeight?: number; fontStyle?: 'normal' | 'italic'; fontFamily?: string; fontSize?: number; underline?: boolean };
export type CaptureText = Rect & {
  k: 'text'; text: string; font: string; size: number; weight: number; italic?: boolean; lh: number; ls: number;
  color: string | null; align: 'left' | 'center' | 'right'; case?: 'none' | 'upper' | 'lower' | 'title';
  underline?: boolean; strike?: boolean; lines: number; spans: CaptureSpan[]; opacity?: number; href?: string; vcenter?: boolean;
};
export type CaptureBox = Rect & {
  k: 'box'; tag: string; fills: CapturePaint[]; strokes: Array<{ color: string; width: number }>;
  sides: Partial<Record<'top' | 'right' | 'bottom' | 'left', { width: number; color: string }>>;
  effects: CaptureEffect[]; radius: number; opacity: number; clip: boolean; children: CaptureNode[]; id?: string; label?: string; href?: string;
};
export type CaptureImage = Rect & { k: 'img'; src: string; fit: 'crop' | 'fit' | 'fill'; radius: number; opacity: number; alt?: string };
export type CaptureSvg = Rect & { k: 'svg'; svg: string; opacity: number };
/** A canvas / iframe / video: only pixels can stand in for it (the host crops them from the screenshot). */
export type CaptureShot = Rect & { k: 'shot'; opacity: number; src?: string };
export type CaptureNode = CaptureBox | CaptureText | CaptureImage | CaptureSvg | CaptureShot;

export type CaptureImportOptions = {
  name: string;
  /** Page band to import (page y range), e.g. one section; default the whole page. */
  range?: { y0: number; y1: number };
  width: number;
  background?: string;
  /** Font family as the page named it → a family the canvas has (bundled or installed). */
  fontFor?: (family: string) => string;
  /** Page URL of a picture → what the image node points at (a downloaded file); null drops the picture. */
  imageFor?: (url: string) => string | null;
};

export type CaptureImport = { node: NodeInput; counts: Record<'frames' | 'texts' | 'images' | 'vectors' | 'shots', number>; dropped: number };

const round = (v: number) => Math.round(v * 100) / 100;
const hasPaint = (b: CaptureBox) => b.fills.length > 0 || b.strokes.length > 0 || b.effects.length > 0 || Object.keys(b.sides).length > 0;
const overlaps = (r: Rect, y0: number, y1: number) => r.y < y1 && r.y + r.h > y0;
const nameOfText = (t: string) => t.replace(/\s+/g, ' ').trim().slice(0, 32) || 'Text';

function boxName(b: CaptureBox): string {
  if (b.label) return b.label;
  if (b.id) return b.id;
  const named: Record<string, string> = { header: 'Header', nav: 'Nav', footer: 'Footer', section: 'Section', main: 'Main', a: 'Link', button: 'Button', ul: 'List', ol: 'List', li: 'Item', form: 'Form', input: 'Input', aside: 'Aside', article: 'Article' };
  return named[b.tag] ?? (b.tag === '::before' || b.tag === '::after' ? 'Decoration' : 'Box');
}

/** The tree with wrapper boxes that paint nothing folded into their parents: what is left is what you see. */
export function captureToNodes(layout: CaptureBox, opts: CaptureImportOptions): CaptureImport {
  const y0 = opts.range?.y0 ?? 0;
  const y1 = opts.range?.y1 ?? layout.y + layout.h;
  const counts = { frames: 0, texts: 0, images: 0, vectors: 0, shots: 0 };
  let dropped = 0;
  const font = opts.fontFor ?? ((f: string) => f);
  const image = opts.imageFor ?? ((u: string) => u);

  const paints = (fills: CapturePaint[]) => fills.flatMap((p): Array<Record<string, unknown>> => {
    if (p.type === 'image') { const src = image(p.src); return src ? [{ type: 'image', src, fit: p.fit ?? 'crop' }] : []; }
    if (p.type === 'solid') return [{ type: 'solid', color: p.color }];
    return [{ type: p.type, stops: p.stops, ...(p.type === 'linear-gradient' ? { angle: p.angle ?? 180 } : {}) }];
  });

  /** Children of `b` as layers placed relative to (ox, oy), with paint-less wrappers flattened. */
  const childrenOf = (b: CaptureBox, ox: number, oy: number): NodeInput[] => {
    const out: NodeInput[] = [];
    for (const c of b.children) {
      if (!overlaps(c, y0, y1)) continue;
      if (c.k === 'box' && !hasPaint(c) && !(c.clip && overflows(c))) {
        out.push(...childrenOf(c, ox, oy).map((n) => (c.opacity < 1 ? { ...n, opacity: round(((n.opacity as number | undefined) ?? 1) * c.opacity) } : n)));
        continue;
      }
      const n = convert(c, ox, oy);
      if (n) out.push(n); else dropped++;
    }
    return out;
  };

  const overflows = (b: CaptureBox) => b.children.some((c) => c.x < b.x - 1 || c.y < b.y - 1 || c.x + c.w > b.x + b.w + 1 || c.y + c.h > b.y + b.h + 1);

  const convert = (c: CaptureNode, ox: number, oy: number): NodeInput | null => {
    const at = { x: round(c.x - ox), y: round(c.y - oy), width: Math.max(1, round(c.w)), height: Math.max(1, round(c.h)) };
    switch (c.k) {
      case 'text': {
        if (!c.text.trim()) return null;
        counts.texts++;
        // Lines are the browser's own (explicit breaks), so the box gets a little slack: a font that measures a
        // bit wider on the canvas must not wrap a line again. Centred / right text grows to both / the left side.
        const single = c.lines <= 1 && !c.text.includes('\n');
        const autoWidth = single && c.align === 'left';
        const slack = autoWidth ? 0 : Math.max(8, Math.round(c.w * 0.06));
        const box = { ...at, x: round(at.x - (c.align === 'center' ? slack / 2 : c.align === 'right' ? slack : 0)), width: round(at.width + slack) };
        return {
          type: 'text', name: nameOfText(c.text), ...box, text: c.text,
          fontFamily: font(c.font), fontSize: round(c.size), fontWeight: Math.min(900, Math.max(100, Math.round(c.weight / 100) * 100)),
          fontStyle: c.italic ? 'italic' : 'normal', lineHeight: c.vcenter ? round(c.h / c.size) : Math.max(0.5, c.lh), letterSpacing: round(c.ls),
          textAlign: c.align, textSizing: autoWidth ? 'auto-width' : 'auto-height',
          textCase: c.case ?? 'none', underline: !!c.underline, strikethrough: !!c.strike,
          fills: c.color ? [{ type: 'solid', color: c.color }] : [],
          ...(c.opacity !== undefined && c.opacity < 1 ? { opacity: round(c.opacity) } : {}),
          spans: c.spans.map((s) => ({
            start: s.start, end: s.end,
            ...(s.color ? { fills: [{ type: 'solid', color: s.color }] } : {}),
            ...(s.fontWeight ? { fontWeight: Math.min(900, Math.max(100, Math.round(s.fontWeight / 100) * 100)) } : {}),
            ...(s.fontStyle ? { fontStyle: s.fontStyle } : {}),
            ...(s.fontFamily ? { fontFamily: font(s.fontFamily) } : {}),
            ...(s.fontSize ? { fontSize: round(s.fontSize) } : {}),
            ...(s.underline ? { underline: true } : {}),
          })),
          ...(c.href ? { meta: { href: c.href } } : {}),
        } as unknown as NodeInput;
      }
      case 'img': {
        const src = image(c.src);
        if (!src) return null;
        counts.images++;
        return { type: 'image', name: c.alt ? nameOfText(c.alt) : 'Image', ...at, src, fit: c.fit, cornerRadius: round(c.radius), ...(c.opacity < 1 ? { opacity: round(c.opacity) } : {}) } as unknown as NodeInput;
      }
      case 'shot': {
        const src = c.src ? image(c.src) : null;
        if (!src) return null;
        counts.shots++;
        return { type: 'image', name: 'Embedded content', ...at, src, fit: 'fill', ...(c.opacity < 1 ? { opacity: round(c.opacity) } : {}) } as unknown as NodeInput;
      }
      case 'svg': {
        try {
          const r = importSvg(c.svg, { width: at.width, height: at.height, name: 'Vector' });
          counts.vectors++;
          return { ...r.node, x: at.x, y: at.y, ...(c.opacity < 1 ? { opacity: round(c.opacity) } : {}) } as NodeInput;
        } catch { return null; }
      }
      case 'box': {
        counts.frames++;
        const kids = childrenOf(c, c.x, c.y);
        // Borders on some sides only: thin rectangles along those edges, above the content.
        for (const [side, s] of Object.entries(c.sides)) {
          if (!s) continue;
          const r = side === 'top' ? { x: 0, y: 0, width: at.width, height: s.width } : side === 'bottom' ? { x: 0, y: at.height - s.width, width: at.width, height: s.width } : side === 'left' ? { x: 0, y: 0, width: s.width, height: at.height } : { x: at.width - s.width, y: 0, width: s.width, height: at.height };
          kids.push({ type: 'rect', name: `Border ${side}`, ...r, fills: [{ type: 'solid', color: s.color }] } as unknown as NodeInput);
        }
        return {
          type: 'frame', name: boxName(c), ...at, layout: 'none', clip: c.clip, cornerRadius: round(c.radius),
          fills: paints(c.fills), strokes: c.strokes.map((s) => ({ color: s.color, width: s.width, align: 'inside' })),
          effects: c.effects.map((e) => ({ ...e })),
          ...(c.opacity < 1 ? { opacity: round(c.opacity) } : {}),
          ...(c.href ? { meta: { href: c.href } } : {}),
          children: kids,
        } as unknown as NodeInput;
      }
    }
  };

  const height = Math.max(1, round(y1 - y0));
  const root = {
    type: 'frame', name: opts.name, x: 0, y: 0, width: opts.width, height, layout: 'none', clip: true,
    // The page ground: the body's own paint, else the page background colour (never both stacked).
    fills: layout.fills.length ? paints(layout.fills) : opts.background ? [{ type: 'solid', color: opts.background }] : [],
    children: childrenOf(layout, 0, y0),
  } as unknown as NodeInput;
  return { node: root, counts, dropped };
}

/** A family the page used ("geistSans", "__Inter_a1b2c3", "Inter Variable") → one of `known`, else the page's own name. */
export function matchFontFamily(family: string, known: readonly string[]): string {
  const norm = (s: string) => s.toLowerCase().replace(/^_+/, '').replace(/_[0-9a-f]{4,}$/, '').replace(/[^a-z0-9]/g, '');
  const want = norm(family);
  const byNorm = new Map(known.map((k) => [norm(k), k]));
  for (const cand of [want, want.replace(/(variable|var|vf)$/, ''), want.replace(/sans$/, ''), want.replace(/(display|text)$/, '')]) {
    const hit = byNorm.get(cand);
    if (hit) return hit;
  }
  return family.replace(/^_+/, '').replace(/_[0-9a-f]{4,}$/, '').replace(/_/g, ' ');
}
