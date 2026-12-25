import type { FrameNode, Node, TextNode } from '@archa/schema';
import type { ArchaDocument } from './document';
import { routeConnectors, routeConnectorsFor } from './connectors';
import { curveBox, styledParagraphs, type RunStyle } from './text';
import { charWidth } from './metrics';

export type TextMeasure = (node: TextNode, maxWidth?: number) => { width: number; height: number };

const MEASURE_CACHE_LIMIT = 2048;
const measureCache = new Map<string, { width: number; height: number }>();

/** Clears the memoized `approxMeasure` cache (useful for tests). */
export function clearMeasureCache(): void {
  measureCache.clear();
}

function spansKey(spans: TextNode['spans']): string {
  if (!spans.length) return '';
  let out = '';
  for (let i = 0; i < spans.length; i++) {
    const s = spans[i]!;
    out += `${i ? ';' : ''}${s.start}:${s.end}:${s.fontFamily ?? ''}:${s.fontSize ?? ''}:${s.fontWeight ?? ''}:${s.fontStyle ?? ''}:${s.letterSpacing ?? ''}`;
  }
  return out;
}

function measureKey(node: TextNode, maxWidth: number | undefined): string {
  return `${node.text}\0${node.textCase}\0${node.list}\0${node.fontFamily}\0${node.fontWeight}\0${node.fontStyle}\0${node.fontSize}\0${node.lineHeight}\0${node.letterSpacing}\0${node.curve ?? 0}\0${maxWidth ?? ''}\0${spansKey(node.spans)}`;
}

/**
 * Text metrics for the core (CLI, core host, renderer mirror): the real advance widths of the bundled fonts
 * (metrics.ts), wrapped like the renderer; rich-text pieces keep their own family, weight and size.
 * (The name stays for compatibility; it is no longer an estimate for bundled fonts.)
 */
export const approxMeasure: TextMeasure = (node, maxWidth) => {
  const key = measureKey(node, maxWidth);
  const cached = measureCache.get(key);
  if (cached) {
    measureCache.delete(key);
    measureCache.set(key, cached);
    return { width: cached.width, height: cached.height };
  }
  const em = (ch: string, st: RunStyle) => charWidth(ch, st);
  const paras = styledParagraphs(node).map((pieces) => pieces.flatMap((p) => [...p.text].map((ch) => ({ ch, w: em(ch, p.style), size: p.style.fontSize }))));
  // A line is as tall as its largest letters.
  const lineH = (chars: Array<{ size: number }>) => Math.max(node.fontSize, ...chars.map((c) => c.size)) * node.lineHeight;
  const sum = (chars: Array<{ w: number }>) => chars.reduce((a, c) => a + c.w, 0);
  let result: { width: number; height: number };
  // Curved text is one line bent into an arc; its box is the arc's.
  if (node.curve) {
    const b = curveBox(sum(paras[0]!), lineH(paras[0]!), node.curve);
    result = { width: b.width, height: b.height };
  } else if (maxWidth === undefined) {
    result = { width: Math.ceil(Math.max(1, ...paras.map(sum))), height: Math.ceil(paras.reduce((h, p) => h + lineH(p), 0)) };
  } else {
    let height = 0;
    for (const para of paras) {
      let line: typeof para = [], word: typeof para = [];
      const flush = () => { height += lineH(line); line = []; };
      for (const c of [...para, null]) {
        if (c && !/\s/.test(c.ch)) { word.push(c); continue; }
        if (line.length && sum(line) + sum(word) > maxWidth) { const trimmed = word; flush(); line = trimmed; } else line.push(...word);
        word = [];
        if (c) line.push(c);
      }
      flush();
    }
    result = { width: maxWidth, height: Math.ceil(height) };
  }
  if (measureCache.size >= MEASURE_CACHE_LIMIT) {
    const oldest = measureCache.keys().next().value;
    if (oldest !== undefined) measureCache.delete(oldest);
  }
  measureCache.set(key, result);
  return { width: result.width, height: result.height };
};

let measure: TextMeasure = approxMeasure;
export const setTextMeasure = (m: TextMeasure) => { measure = m; };

type Mutable = { -readonly [K in keyof Node]: Node[K] };

/**
 * Narrow flexbox (blueprint DOCUMENT_MODEL/03): row/column, gap, padding, align, justify,
 * sizing fixed/hug/fill. Deterministic, so the renderer mirror reproduces it from the same ops.
 *
 * When `changedIds` is supplied, only the highest contiguous auto-layout ancestor subtree for
 * each changed node and connectors touching those subtrees are updated (producing the same
 * result as a full pass when the rest of the document was already laid out).
 */
export function runLayout(doc: ArchaDocument, changedIds?: Iterable<string>): void {
  if (!changedIds) {
    for (const page of doc.pages) layoutNode(doc, page.rootId);
    // Connectors last: they follow the boxes layout just placed.
    routeConnectors(doc);
    return;
  }

  const roots = new Set<string>();
  const affected = new Set<string>();
  for (const id of changedIds) {
    let cur = doc.get(id);
    // Deleted or unknown id: fall back to full layout so old parents and dangling connectors stay exact.
    if (!cur) {
      for (const page of doc.pages) layoutNode(doc, page.rootId);
      routeConnectors(doc);
      return;
    }
    affected.add(id);
    let root = id;
    while (cur.parentId) {
      const parent = doc.get(cur.parentId);
      if (parent && parent.type === 'frame' && parent.layout !== 'none') {
        root = parent.id;
        cur = parent;
      } else {
        break;
      }
    }
    roots.add(root);
  }
  if (roots.size === 0) return;

  // Skip any root that sits inside another dirty root so each subtree runs once.
  const topRoots: string[] = [];
  for (const r of roots) {
    let covered = false;
    for (const other of roots) {
      if (other !== r && doc.isAncestor(other, r)) {
        covered = true;
        break;
      }
    }
    if (!covered) topRoots.push(r);
  }

  for (const r of topRoots) {
    layoutNode(doc, r);
    for (const n of doc.walk(r)) affected.add(n.id);
  }
  routeConnectorsFor(doc, affected);
}

function layoutNode(doc: ArchaDocument, id: string): void {
  const node = doc.get(id);
  if (!node) return;
  if (node.type === 'text') sizeText(node);
  for (const child of doc.children(id)) layoutNode(doc, child.id);
  if (node.type === 'frame' && node.layout !== 'none') layoutFrame(doc, node);
}

function sizeText(node: TextNode, forcedWidth?: number) {
  const m = node as Mutable & TextNode;
  if (forcedWidth !== undefined) {
    m.width = forcedWidth;
    if (node.textSizing !== 'fixed') m.height = measure(node, forcedWidth).height;
    return;
  }
  // A curve sizes the box to its arc whatever the text sizing.
  if (node.textSizing === 'auto-width' || node.curve) Object.assign(m, measure(node));
  else if (node.textSizing === 'auto-height') m.height = measure(node, node.width).height;
}

function layoutFrame(doc: ArchaDocument, frame: FrameNode) {
  if (frame.wrap > 0) return layoutGrid(doc, frame);
  const row = frame.layout === 'row';
  const kids = doc.children(frame.id).filter((c) => c.visible && !c.absolute);
  const main = (n: Node) => (row ? n.width : n.height);
  const cross = (n: Node) => (row ? n.height : n.width);
  const mainSizing = (n: Node) => (row ? n.sizing.horizontal : n.sizing.vertical);
  const crossSizing = (n: Node) => (row ? n.sizing.vertical : n.sizing.horizontal);
  const p = frame.padding;
  const padMainStart = row ? p.left : p.top;
  const padMain = row ? p.left + p.right : p.top + p.bottom;
  const padCrossStart = row ? p.top : p.left;
  const padCross = row ? p.top + p.bottom : p.left + p.right;
  const gaps = Math.max(0, kids.length - 1) * frame.gap;
  const f = frame as Mutable & FrameNode;

  // Cross-axis fill first when the frame's cross size is known, so wrapped text measures at its final width.
  if ((row ? frame.sizing.vertical : frame.sizing.horizontal) !== 'hug') {
    const known = Math.max(0, cross(frame) - padCross);
    for (const k of kids) {
      if (crossSizing(k) !== 'fill') continue;
      setCross(k as Mutable, known);
      if (k.type === 'text' && !row) sizeText(k, k.width);
      if (k.type === 'frame' && k.layout !== 'none') layoutFrame(doc, k);
    }
  }

  // Hug: the frame takes the size of its content (fill children count as 0 on the main axis).
  const fixedMain = kids.filter((k) => mainSizing(k) !== 'fill').reduce((s, k) => s + main(k), 0);
  if ((row ? frame.sizing.horizontal : frame.sizing.vertical) === 'hug') setMain(f, fixedMain + gaps + padMain);
  if ((row ? frame.sizing.vertical : frame.sizing.horizontal) === 'hug') {
    const maxCross = Math.max(0, ...kids.filter((k) => crossSizing(k) !== 'fill').map(cross));
    setCross(f, maxCross + padCross);
  }

  const innerMain = Math.max(0, main(frame) - padMain);
  const innerCross = Math.max(0, cross(frame) - padCross);
  const fillers = kids.filter((k) => mainSizing(k) === 'fill');
  const share = fillers.length ? Math.max(0, innerMain - fixedMain - gaps) / fillers.length : 0;

  for (const k of kids) {
    const m = k as Mutable;
    if (mainSizing(k) === 'fill') setMainOf(m, share);
    if (crossSizing(k) === 'fill') setCrossOf(m, innerCross);
    if (k.type === 'text' && k.sizing.horizontal === 'fill') sizeText(k, k.width);
  }

  const used = kids.reduce((s, k) => s + main(k), 0) + gaps;
  const free = Math.max(0, innerMain - used);
  let cursor = padMainStart;
  let gap = frame.gap;
  if (frame.justify === 'center') cursor += free / 2;
  else if (frame.justify === 'end') cursor += free;
  else if (frame.justify === 'space-between' && kids.length > 1) gap += free / (kids.length - 1);
  else if (frame.justify === 'space-around' && kids.length) { cursor += free / kids.length / 2; gap += free / kids.length; }

  for (const k of kids) {
    const m = k as Mutable;
    const crossFree = innerCross - cross(k);
    const crossPos = padCrossStart + (frame.align === 'center' ? crossFree / 2 : frame.align === 'end' ? crossFree : 0);
    if (row) { m.x = round(cursor); m.y = round(crossPos); } else { m.y = round(cursor); m.x = round(crossPos); }
    cursor += main(k) + gap;
  }

  // Top-down pass: a child frame that just received a fill size lays out its own children again.
  for (const k of kids) {
    if (k.type === 'frame' && k.layout !== 'none' && (mainSizing(k) === 'fill' || crossSizing(k) === 'fill')) layoutFrame(doc, k);
  }

  function setMain(n: Mutable, v: number) { if (row) n.width = round(v); else n.height = round(v); }
  function setCross(n: Mutable, v: number) { if (row) n.height = round(v); else n.width = round(v); }
  function setMainOf(n: Mutable, v: number) { setMain(n, v); }
  function setCrossOf(n: Mutable, v: number) { setCross(n, v); }
}

/**
 * Grid (blueprint DOCUMENT_MODEL/03 → Grid): `wrap` items per line, then a new line — CSS
 * `grid-template-columns: repeat(wrap, 1fr)` for a row layout, `grid-auto-flow: column` with
 * `wrap` rows for a column layout. Tracks are equal shares of a fixed/fill frame, or as wide as
 * their widest item in a hugging frame. A line is as tall as its tallest item; `fill` children take
 * their cell, the others sit in it by justify (main axis) and align (cross axis).
 */
function layoutGrid(doc: ArchaDocument, frame: FrameNode) {
  const row = frame.layout !== 'column';
  const per = frame.wrap;
  const kids = doc.children(frame.id).filter((c) => c.visible && !c.absolute);
  const main = (n: Node) => (row ? n.width : n.height);
  const cross = (n: Node) => (row ? n.height : n.width);
  const mainSizing = (n: Node) => (row ? n.sizing.horizontal : n.sizing.vertical);
  const crossSizing = (n: Node) => (row ? n.sizing.vertical : n.sizing.horizontal);
  const setMain = (n: Mutable, v: number) => { if (row) n.width = round(v); else n.height = round(v); };
  const setCross = (n: Mutable, v: number) => { if (row) n.height = round(v); else n.width = round(v); };
  const relayout = (k: Node) => {
    if (k.type === 'text') sizeText(k, k.width);
    if (k.type === 'frame' && k.layout !== 'none') layoutFrame(doc, k);
  };
  const p = frame.padding;
  const padMainStart = row ? p.left : p.top, padMain = row ? p.left + p.right : p.top + p.bottom;
  const padCrossStart = row ? p.top : p.left, padCross = row ? p.top + p.bottom : p.left + p.right;
  const lineGap = frame.lineGap ?? frame.gap;
  const f = frame as Mutable & FrameNode;
  const cols = Math.max(1, Math.min(per, kids.length));
  const lines: Node[][] = [];
  for (let i = 0; i < kids.length; i += per) lines.push(kids.slice(i, i + per));

  // Main-axis tracks: equal shares of a known size, else each as wide as its widest item.
  let track: number[];
  if (mainSizing(frame) === 'hug') {
    track = Array.from({ length: cols }, (_, j) => Math.max(0, ...kids.filter((k, i) => i % per === j && mainSizing(k) !== 'fill').map(main)));
    setMain(f, track.reduce((a, b) => a + b, 0) + frame.gap * (cols - 1) + padMain);
  } else {
    const share = Math.max(0, (main(frame) - padMain - frame.gap * (per - 1)) / per);
    track = Array.from({ length: per }, () => share);
  }
  kids.forEach((k, i) => {
    if (mainSizing(k) !== 'fill') return;
    setMain(k as Mutable, track[i % per]!);
    // Text in a row grid wraps at the cell width; its height follows.
    if (row) relayout(k);
  });
  for (const k of kids) if (k.type === 'frame' && k.layout !== 'none' && mainSizing(k) === 'fill') layoutFrame(doc, k);

  // Lines are as deep as their deepest item; cross-fill items stretch to their line.
  const depth = lines.map((line) => Math.max(0, ...line.filter((k) => crossSizing(k) !== 'fill').map(cross)));
  lines.forEach((line, l) => {
    for (const k of line) if (crossSizing(k) === 'fill') { setCross(k as Mutable, depth[l]!); if (!row) relayout(k); else if (k.type === 'frame' && k.layout !== 'none') layoutFrame(doc, k); }
  });
  if (crossSizing(frame) === 'hug') setCross(f, depth.reduce((a, b) => a + b, 0) + lineGap * Math.max(0, lines.length - 1) + padCross);

  let at = padCrossStart;
  lines.forEach((line, l) => {
    let x = padMainStart;
    line.forEach((k, j) => {
      const m = k as Mutable;
      const w = track[j] ?? 0;
      const free = Math.max(0, w - main(k)), crossFree = Math.max(0, depth[l]! - cross(k));
      const mainPos = x + (frame.justify === 'center' ? free / 2 : frame.justify === 'end' ? free : 0);
      const crossPos = at + (frame.align === 'center' ? crossFree / 2 : frame.align === 'end' ? crossFree : 0);
      if (row) { m.x = round(mainPos); m.y = round(crossPos); } else { m.y = round(mainPos); m.x = round(crossPos); }
      x += w + frame.gap;
    });
    at += depth[l]! + lineGap;
  });
}

const round = (n: number) => Math.round(n * 100) / 100;
