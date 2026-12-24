import type { Document } from '@archa/bindings';
import { ArchaDocument, type Rect } from '@archa/core';
import { hexToColor, isContainer, nodeSchema, type Node } from '@archa/schema';

/**
 * Converts Tauri's `Document` JSON shape (`@archa/bindings`) into `@archa/core`'s `ArchaDocument`
 * so the Slides view can reuse the exact same `@archa/render` full canvas renderer as the editor.
 *
 * Unknown or incomplete nodes are normalized with safe defaults so legacy/partial documents render
 * instead of crashing the whole slide view.
 */
export function toArchaDocument(doc: Document | null | undefined, revision = 0): ArchaDocument | null {
  if (!doc || !Array.isArray(doc.pages) || doc.pages.length === 0) return null;

  const rawNodes = doc.nodes as unknown as Record<string, Record<string, unknown>>;
  const normalizedNodes: Record<string, Node> = {};

  for (const [id, raw] of Object.entries(rawNodes)) {
    if (!raw || typeof raw !== 'object') continue;
    const candidate = normalizeRawNode(id, raw);
    const parsed = nodeSchema.safeParse(candidate);
    if (parsed.success) {
      normalizedNodes[id] = parsed.data;
    }
  }

  // Ensure every page root exists so ArchaDocument.children/walk never throws.
  for (const page of doc.pages) {
    if (!normalizedNodes[page.rootId]) {
      const rootParsed = nodeSchema.safeParse({
        id: page.rootId,
        type: 'page',
        name: page.name || 'Page 1',
        parentId: null,
        children: [],
      });
      if (rootParsed.success) {
        normalizedNodes[page.rootId] = rootParsed.data;
      }
    }
  }

  const meta = doc.meta as unknown as {
    id?: string;
    name?: string;
    formatVersion?: number;
    createdWith?: string;
  };

  return new ArchaDocument(
    {
      meta: {
        id: meta?.id || 'doc',
        name: meta?.name || 'Untitled',
        formatVersion: typeof meta?.formatVersion === 'number' ? meta.formatVersion : 1,
        createdWith: meta?.createdWith || 'archadev',
      },
      pages: doc.pages.map((p) => ({ id: p.id, name: p.name, rootId: p.rootId })),
      nodes: normalizedNodes,
    },
    revision,
  );
}

function normalizeColor(value: unknown): unknown {
  if (typeof value === 'string') {
    try {
      return hexToColor(value);
    } catch {
      return value;
    }
  }
  return value;
}

function normalizePaint(fill: unknown): unknown {
  if (typeof fill === 'string') {
    return { type: 'solid', color: normalizeColor(fill), visible: true };
  }
  if (!fill || typeof fill !== 'object') return fill;
  const p = { ...(fill as Record<string, unknown>) };
  if ('color' in p) p.color = normalizeColor(p.color);
  if (Array.isArray(p.stops)) {
    p.stops = p.stops.map((stop) =>
      stop && typeof stop === 'object'
        ? { ...(stop as Record<string, unknown>), color: normalizeColor((stop as Record<string, unknown>).color) }
        : stop,
    );
  }
  return p;
}

function normalizeRawNode(id: string, raw: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = { ...raw };
  out.id = typeof raw.id === 'string' && raw.id ? raw.id : id;
  out.name = typeof raw.name === 'string' ? raw.name : String(raw.type ?? 'Layer');
  out.parentId = typeof raw.parentId === 'string' ? raw.parentId : null;
  out.x = typeof raw.x === 'number' && Number.isFinite(raw.x) ? raw.x : 0;
  out.y = typeof raw.y === 'number' && Number.isFinite(raw.y) ? raw.y : 0;
  out.width = typeof raw.width === 'number' && Number.isFinite(raw.width) ? raw.width : 0;
  out.height = typeof raw.height === 'number' && Number.isFinite(raw.height) ? raw.height : 0;
  out.rotation = typeof raw.rotation === 'number' && Number.isFinite(raw.rotation) ? raw.rotation : 0;
  out.opacity = typeof raw.opacity === 'number' && Number.isFinite(raw.opacity) ? raw.opacity : 1;
  out.visible = raw.visible !== false;
  out.locked = raw.locked === true;

  if (Array.isArray(raw.fills)) {
    out.fills = raw.fills
      .map(normalizePaint)
      .filter((fill) => fill && typeof fill === 'object');
  }

  if (Array.isArray(raw.strokes)) {
    out.strokes = raw.strokes.map((stroke) =>
      stroke && typeof stroke === 'object'
        ? { ...(stroke as Record<string, unknown>), color: normalizeColor((stroke as Record<string, unknown>).color) }
        : stroke,
    );
  }

  if (Array.isArray(raw.effects)) {
    out.effects = raw.effects.map((fx) => {
      if (!fx || typeof fx !== 'object') return fx;
      const e = { ...(fx as Record<string, unknown>) };
      if ('color' in e) e.color = normalizeColor(e.color);
      return e;
    });
  }

  if (raw.type === 'page' || raw.type === 'frame' || raw.type === 'group') {
    out.children = Array.isArray(raw.children)
      ? raw.children.filter((cid): cid is string => typeof cid === 'string')
      : [];
  }

  if (raw.type === 'text') {
    out.text = typeof raw.text === 'string' ? raw.text : '';
    out.spans = Array.isArray(raw.spans)
      ? raw.spans.map((span) => {
          if (!span || typeof span !== 'object') return span;
          const s = { ...(span as Record<string, unknown>) };
          if ('color' in s) s.color = normalizeColor(s.color);
          return s;
        })
      : [];
  }

  if (raw.type === 'embed') {
    out.url = typeof raw.url === 'string' ? raw.url : '';
  }

  return out;
}

/** Computes a fit-to-container zoom scale for a slide with small bounds safety. */
export function computeSlideScale(
  slideWidth: number,
  slideHeight: number,
  boxWidth: number,
  boxHeight: number,
  minScale = 0.05,
  maxScale = 2,
): number {
  const s = Math.min(
    boxWidth / Math.max(1, slideWidth),
    boxHeight / Math.max(1, slideHeight),
  );
  return Math.max(minScale, Math.min(maxScale, s));
}

/** Computes a node's bounds relative to its owning slide frame's top-left corner. */
export function nodeBoundsInSlide(
  doc: ArchaDocument,
  slideId: string,
  nodeId: string,
): Rect | null {
  const slide = doc.get(slideId);
  const node = doc.get(nodeId);
  if (!slide || !node) return null;
  const sb = doc.worldBounds(slideId);
  const nb = doc.worldBounds(nodeId);
  return {
    x: nb.x - sb.x,
    y: nb.y - sb.y,
    width: nb.width,
    height: nb.height,
  };
}

/**
 * Hit-tests a point in slide-local coordinates (`px`, `py`) against the slide's visible, unlocked
 * descendants in reverse paint order (top-most first). Returns the deepest matching node id, or
 * null when hitting empty slide background.
 */
export function findSlideNodeAt(
  doc: ArchaDocument,
  slideId: string,
  px: number,
  py: number,
): Node | null {
  const slide = doc.get(slideId);
  if (!slide || !isContainer(slide)) return null;

  const hitChildren = (container: Node, localX: number, localY: number): Node | null => {
    if (!isContainer(container)) return null;
    for (let i = container.children.length - 1; i >= 0; i -= 1) {
      const childId = container.children[i];
      const child = childId ? doc.get(childId) : undefined;
      if (!child?.visible || child.locked) continue;

      const pt = toNodeLocalPoint(child, localX, localY);
      if (pt.x < 0 || pt.y < 0 || pt.x > Math.max(1, child.width) || pt.y > Math.max(1, child.height)) {
        // Unclipped frames/groups may still have visible children extending outside.
        if ((child.type === 'frame' && !child.clip) || child.type === 'group') {
          const deep = hitChildren(child, pt.x, pt.y);
          if (deep) return deep;
        }
        continue;
      }

      if (isContainer(child)) {
        const deep = hitChildren(child, pt.x, pt.y);
        if (deep) return deep;
      }
      return child;
    }
    return null;
  };

  return hitChildren(slide, px, py);
}

function toNodeLocalPoint(node: Node, parentX: number, parentY: number): { x: number; y: number } {
  let x = parentX - node.x;
  let y = parentY - node.y;
  if (node.rotation && node.type !== 'connector') {
    const cx = node.width / 2;
    const cy = node.height / 2;
    const rad = (-node.rotation * Math.PI) / 180;
    const cos = Math.cos(rad);
    const sin = Math.sin(rad);
    const dx = x - cx;
    const dy = y - cy;
    x = cx + dx * cos - dy * sin;
    y = cy + dx * sin + dy * cos;
  }
  return { x, y };
}
