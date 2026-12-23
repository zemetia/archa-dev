import type { Document } from '@archa/bindings';

/**
 * DOM-free slide model ported from Electron v1.20.0 `apps/desktop/src/renderer/lib/slides.ts`.
 * Works directly on Tauri's `Document` JSON shape (flat `nodes` map + `pages` array),
 * emitting standard `op: 'insert' | 'update' | 'move' | 'delete'` ops for lossless round-trip.
 */

export type SlideSize = { width: number; height: number };
export type SlidePreset = SlideSize & {
  id: string;
  label: string;
  group: 'Presentation' | 'Document' | 'Social';
};

export interface SlideNode {
  id: string;
  type: string;
  name: string;
  parentId: string | null;
  x: number;
  y: number;
  width: number;
  height: number;
  visible: boolean;
  locked?: boolean;
  opacity?: number;
  children?: string[];
  fills?: Array<string | { type: string; color?: string; visible?: boolean; src?: string }>;
  cornerRadius?: number;
  clip?: boolean;
  text?: string;
  fontSize?: number;
  fontWeight?: number;
  fontFamily?: string;
  textAlign?: 'left' | 'center' | 'right';
  src?: string;
  fit?: 'fill' | 'fit' | 'crop';
  url?: string;
  [key: string]: unknown;
}

export type SlideOp =
  | { op: 'insert'; node: SlideNode; parentId: string; index: number }
  | { op: 'update'; id: string; patch: Record<string, unknown> }
  | { op: 'move'; id: string; parentId: string; index: number }
  | { op: 'delete'; id: string };

export const SLIDE_PRESETS: readonly SlidePreset[] = [
  { id: '16:9', label: 'Presentation 16:9', group: 'Presentation', width: 1920, height: 1080 },
  { id: '4:3', label: 'Presentation 4:3', group: 'Presentation', width: 1600, height: 1200 },
  { id: '5:4', label: 'Presentation 5:4', group: 'Presentation', width: 1500, height: 1200 },
  { id: 'a4-portrait', label: 'A4 portrait', group: 'Document', width: 794, height: 1123 },
  { id: 'a4-landscape', label: 'A4 landscape', group: 'Document', width: 1123, height: 794 },
  { id: 'letter', label: 'US Letter', group: 'Document', width: 816, height: 1056 },
  { id: 'square', label: 'Square post', group: 'Social', width: 1080, height: 1080 },
  { id: 'portrait', label: 'Portrait post 4:5', group: 'Social', width: 1080, height: 1350 },
  { id: 'story', label: 'Story 9:16', group: 'Social', width: 1080, height: 1920 },
];

export const DEFAULT_SLIDE_SIZE: SlideSize = { width: 1920, height: 1080 };
const GAP = 80;
const MAX_SIDE = 10000;

let idSeq = 0;
export function makeNodeId(prefix = 'n'): string {
  idSeq += 1;
  return `${prefix}_${Date.now().toString(36)}_${idSeq.toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
}

export function nodesMap(doc: Document): Record<string, SlideNode> {
  return doc.nodes as unknown as Record<string, SlideNode>;
}

export function pageRootId(doc: Document): string | null {
  return doc.pages[0]?.rootId ?? null;
}

export function childrenOf(doc: Document, parentId: string): SlideNode[] {
  const map = nodesMap(doc);
  const parent = map[parentId];
  if (!parent || !Array.isArray(parent.children)) return [];
  return parent.children
    .map((id) => map[id])
    .filter((n): n is SlideNode => Boolean(n));
}

export function slideFrames(doc: Document, rootId: string): SlideNode[] {
  return childrenOf(doc, rootId).filter((n) => n.type === 'frame' && n.visible !== false);
}

export function presetFor(size: SlideSize): SlidePreset | undefined {
  return SLIDE_PRESETS.find(
    (p) => p.width === Math.round(size.width) && p.height === Math.round(size.height),
  );
}

export function sizeLabel(size: SlideSize): string {
  return (
    presetFor(size)?.label ?? `Custom ${Math.round(size.width)}×${Math.round(size.height)}`
  );
}

export function parseSize(width: string, height: string): SlideSize | null {
  const w = Math.round(Number(width));
  const h = Math.round(Number(height));
  if (!Number.isFinite(w) || !Number.isFinite(h) || w < 1 || h < 1 || w > MAX_SIDE || h > MAX_SIDE) {
    return null;
  }
  return { width: w, height: h };
}

export function defaultSizeAt(slides: readonly SlideNode[], at: number): SlideSize {
  const ref = slides[at - 1] ?? slides[at];
  return ref
    ? { width: Math.round(ref.width), height: Math.round(ref.height) }
    : DEFAULT_SLIDE_SIZE;
}

interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export function placeSlide(
  rects: readonly Rect[],
  prev: Rect | undefined,
  size: SlideSize,
): { x: number; y: number } {
  if (!rects.length) return { x: 0, y: 0 };
  const start = prev ?? {
    x: Math.min(...rects.map((r) => r.x)),
    y: Math.min(...rects.map((r) => r.y)),
    width: 0,
    height: 0,
  };
  const c = { x: start.x + start.width + (prev ? GAP : 0), y: start.y, ...size };
  const hit = () =>
    rects.find(
      (r) =>
        c.x < r.x + r.width + GAP &&
        c.x + c.width + GAP > r.x &&
        c.y < r.y + r.height + GAP &&
        c.y + c.height + GAP > r.y,
    );
  for (let r = hit(); r; r = hit()) c.x = r.x + r.width + GAP;
  return { x: Math.round(c.x), y: Math.round(c.y) };
}

function uniqueName(taken: Set<string>, prefix = 'Slide'): string {
  let n = 1;
  while (taken.has(`${prefix} ${n}`)) n += 1;
  return `${prefix} ${n}`;
}

export function newSlideOps(
  doc: Document,
  rootId: string,
  at: number,
  size: SlideSize,
): { ops: SlideOp[]; rootId: string; name: string } {
  const slides = slideFrames(doc, rootId);
  const pos = Math.max(0, Math.min(at, slides.length));
  const children = childrenOf(doc, rootId);
  const next = slides[pos];
  const prev = slides[pos - 1];
  const index = next
    ? children.findIndex((n) => n.id === next.id)
    : prev
      ? children.findIndex((n) => n.id === prev.id) + 1
      : children.length;
  const rects = children
    .filter((n) => n.visible !== false)
    .map((n) => ({ x: n.x, y: n.y, width: n.width, height: n.height }));
  const { x, y } = placeSlide(
    rects,
    prev ? { x: prev.x, y: prev.y, width: prev.width, height: prev.height } : undefined,
    size,
  );
  const name = uniqueName(new Set(children.map((n) => n.name)));
  const id = makeNodeId('slide');
  const node: SlideNode = {
    id,
    type: 'frame',
    name,
    parentId: rootId,
    x,
    y,
    width: size.width,
    height: size.height,
    visible: true,
    fills: [{ type: 'solid', color: '#ffffff', visible: true }],
    clip: true,
    children: [],
  };
  return { ops: [{ op: 'insert', node, parentId: rootId, index }], rootId: id, name };
}

export function resizeSlideOps(node: SlideNode, size: SlideSize): SlideOp[] {
  if (Math.round(node.width) === size.width && Math.round(node.height) === size.height) return [];
  return [
    {
      op: 'update',
      id: node.id,
      patch: {
        width: size.width,
        height: size.height,
        sizing: { horizontal: 'fixed', vertical: 'fixed' },
      },
    },
  ];
}

export function moveSlideOps(
  doc: Document,
  rootId: string,
  id: string,
  to: number,
): SlideOp[] {
  const slides = slideFrames(doc, rootId);
  const from = slides.findIndex((n) => n.id === id);
  if (from < 0) return [];
  const pos = Math.max(0, Math.min(to, slides.length - 1));
  if (pos === from) return [];
  const rest = slides.filter((n) => n.id !== id);
  const kids = childrenOf(doc, rootId).filter((n) => n.id !== id);
  const next = rest[pos];
  const last = rest[rest.length - 1];
  const index = next
    ? kids.findIndex((n) => n.id === next.id)
    : last
      ? kids.findIndex((n) => n.id === last.id) + 1
      : 0;
  return [{ op: 'move', id, parentId: rootId, index }];
}

export function duplicateSlideOps(
  doc: Document,
  rootId: string,
  id: string,
): { ops: SlideOp[]; rootId: string } | null {
  const map = nodesMap(doc);
  const orig = map[id];
  if (!orig || orig.parentId !== rootId) return null;
  const children = childrenOf(doc, rootId);
  const rects = children
    .filter((c) => c.visible !== false)
    .map((c) => ({ x: c.x, y: c.y, width: c.width, height: c.height }));
  const at = placeSlide(
    rects,
    { x: orig.x, y: orig.y, width: orig.width, height: orig.height },
    { width: orig.width, height: orig.height },
  );
  const ops: SlideOp[] = [];
  const clone = (nodeId: string, parentId: string, index: number, isRoot: boolean): string => {
    const src = map[nodeId];
    if (!src) return '';
    const newId = makeNodeId(src.type);
    const copied: SlideNode = {
      ...structuredClone(src),
      id: newId,
      parentId,
      ...(isRoot ? { x: at.x, y: at.y, name: `${src.name} copy` } : {}),
      ...(Array.isArray(src.children) ? { children: [] } : {}),
    };
    ops.push({ op: 'insert', node: copied, parentId, index });
    if (Array.isArray(src.children)) {
      src.children.forEach((childId, i) => {
        clone(childId, newId, i, false);
      });
    }
    return newId;
  };
  const newRootId = clone(id, rootId, children.findIndex((c) => c.id === id) + 1, true);
  return { ops, rootId: newRootId };
}

export function firstFillHex(node: SlideNode, fallback = '#ffffff'): string {
  const fill = node.fills?.[0];
  if (!fill) return fallback;
  if (typeof fill === 'string') return fill;
  if (fill.visible === false) return fallback;
  return fill.color ?? fallback;
}

const BLOCKED_EMBED_HOSTS = new Set(['tauri.localhost']);

function hasControlChar(s: string): boolean {
  for (let i = 0; i < s.length; i += 1) {
    const code = s.charCodeAt(i);
    if (code < 0x20 || code === 0x7f) return true;
  }
  return false;
}

function expandIpv6(addr: string): number[] | null {
  const halves = addr.split('::');
  if (halves.length > 2) return null;
  const parseGroup = (part: string): number[] | null => {
    if (!part) return [];
    const tokens = part.split(':');
    const out: number[] = [];
    for (let i = 0; i < tokens.length; i += 1) {
      const tok = tokens[i];
      if (tok === undefined) return null;
      if (tok.includes('.')) {
        if (i !== tokens.length - 1) return null;
        const octets = tok.split('.').map((o) => (/^\d+$/.test(o) ? Number(o) : -1));
        const [a, b, c, d] = octets;
        if (
          octets.length !== 4 ||
          a === undefined ||
          b === undefined ||
          c === undefined ||
          d === undefined ||
          octets.some((o) => o < 0 || o > 255)
        ) {
          return null;
        }
        out.push((a << 8) | b, (c << 8) | d);
      } else if (/^[0-9a-f]{1,4}$/i.test(tok)) {
        out.push(Number.parseInt(tok, 16));
      } else {
        return null;
      }
    }
    return out;
  };
  const left = parseGroup(halves[0] ?? '');
  if (!left) return null;
  if (halves.length === 1) return left.length === 8 ? left : null;
  const right = parseGroup(halves[1] ?? '');
  if (!right) return null;
  const missing = 8 - left.length - right.length;
  if (missing < 0) return null;
  return [...left, ...new Array<number>(missing).fill(0), ...right];
}

function isLinkLocalIpv4Hextet(hi: number): boolean {
  return ((hi >> 8) & 0xff) === 169 && (hi & 0xff) === 254;
}

function isLinkLocalIp(host: string): boolean {
  const parts = host.split('.');
  if (parts.length === 4 && parts[0] === '169' && parts[1] === '254') {
    return parts.every((p) => /^\d+$/.test(p) && Number(p) >= 0 && Number(p) <= 255);
  }
  const bare = host.replace(/^\[|\]$/g, '').toLowerCase();
  if (!bare.includes(':')) return false;
  const seg = expandIpv6(bare);
  if (!seg) return false;
  const [s0, s1, s2, s3, s4, s5, s6, s7] = seg;
  if (
    s0 === undefined ||
    s1 === undefined ||
    s2 === undefined ||
    s3 === undefined ||
    s4 === undefined ||
    s5 === undefined ||
    s6 === undefined ||
    s7 === undefined
  ) {
    return false;
  }
  // IPv4-mapped (`::ffff:a9fe:a9fe`)
  const isMapped = s0 === 0 && s1 === 0 && s2 === 0 && s3 === 0 && s4 === 0 && s5 === 0xffff;
  // IPv4-compatible (`::a9fe:a9fe` / `::169.254.169.254`)
  const isCompat = s0 === 0 && s1 === 0 && s2 === 0 && s3 === 0 && s4 === 0 && s5 === 0;
  // SIIT IPv4-translated (`::ffff:0:a9fe:a9fe`)
  const isSiit = s0 === 0 && s1 === 0 && s2 === 0 && s3 === 0 && s4 === 0xffff && s5 === 0;
  // NAT64 well-known `64:ff9b::/96` (RFC 6052) and local-use `64:ff9b:1::/48` (RFC 8215)
  const isNat64WellKnown =
    s0 === 0x0064 && s1 === 0xff9b && s2 === 0 && s3 === 0 && s4 === 0 && s5 === 0;
  const isNat64Local = s0 === 0x0064 && s1 === 0xff9b && s2 === 0x0001;
  if (isMapped || isCompat || isSiit || isNat64WellKnown || isNat64Local) {
    return isLinkLocalIpv4Hextet(s6);
  }
  // 6to4 (`2002:a9fe:a9fe::/48`, RFC 3056) embeds IPv4 in segments 1..2
  if (s0 === 0x2002) {
    return isLinkLocalIpv4Hextet(s1);
  }
  // Teredo (`2001:0000::/32`, RFC 4380) embeds server IPv4 in 2..3 and XOR-inverted client IPv4 in 6..7
  if (s0 === 0x2001 && s1 === 0x0000) {
    return isLinkLocalIpv4Hextet(s2) || isLinkLocalIpv4Hextet(s6 ^ 0xffff);
  }
  return false;
}

/** Returns true only for http(s) URLs whose canonical host is not the Tauri origin or 169.254.0.0/16. */
export function isSafeEmbedUrl(raw: string | undefined | null): boolean {
  if (!raw || hasControlChar(raw) || raw.includes('\\')) return false;
  try {
    const parsed = new URL(raw.trim());
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return false;
    const host = parsed.hostname.toLowerCase().replace(/\.+$/, '');
    if (!host || BLOCKED_EMBED_HOSTS.has(host) || isLinkLocalIp(host)) return false;
    return true;
  } catch {
    return false;
  }
}

/** Normalizes user-entered embed URLs; returns '' for any non-http(s) scheme or Tauri origin. */
export function normalizeEmbedUrl(raw: string): string {
  const v = raw.trim();
  if (!v) return '';
  // Reject raw Windows/UNC/POSIX paths immediately.
  if (/^[a-zA-Z]:[\\/]/.test(v) || v.startsWith('\\\\') || /^\/(?!\/)/.test(v)) return '';
  if (/^(localhost|127(\.\d+){3}|0\.0\.0\.0|\[::1\])(:\d+)?([/?#]|$)/i.test(v)) {
    const candidate = `http://${v}`;
    return isSafeEmbedUrl(candidate) ? candidate : '';
  }
  const m = /^([a-z][a-z0-9+.-]*):(.*)$/i.exec(v);
  if (m && !/^\d+([/?#]|$)/.test(m[2] ?? '')) {
    const scheme = (m[1] ?? '').toLowerCase();
    if (scheme !== 'http' && scheme !== 'https') return '';
    return isSafeEmbedUrl(v) ? v : '';
  }
  const candidate = `https://${v}`;
  return isSafeEmbedUrl(candidate) ? candidate : '';
}
