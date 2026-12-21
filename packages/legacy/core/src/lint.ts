import { contrastRatio, hasVisual, isContainer, paintColor, type Color, type Issue, type Node } from '@archa/schema';
import type { ArchaDocument } from './document';

/**
 * Cheap structural checks returned in every agent reply (blueprint MCP/03).
 * Each rule names the node and the remedy.
 */
export function lint(doc: ArchaDocument, scope: Iterable<string>): Issue[] {
  const issues: Issue[] = [];
  const seen = new Set<string>();
  for (const id of scope) {
    for (const n of doc.walk(id)) {
      if (seen.has(n.id)) continue;
      seen.add(n.id);
      check(doc, n, issues);
    }
  }
  return issues;
}

function push(issues: Issue[], n: Node, rule: string, message: string, remedy: string) {
  issues.push({ rule, nodeId: n.id, nodeName: n.name, message, remedy });
}

function check(doc: ArchaDocument, n: Node, issues: Issue[]) {
  if (n.type === 'page' || !n.visible) return;
  const parent = n.parentId ? doc.get(n.parentId) : undefined;

  if (n.type === 'text' && !n.fills.some((f) => f.visible)) push(issues, n, 'text/no-fill', 'text has no fill and is invisible', 'add a fill, e.g. fills: ["#111111"]');
  if (n.type === 'text' && !n.text.trim()) push(issues, n, 'text/empty', 'text is empty', 'set text or remove the node');
  if ((n.width <= 0.5 || n.height <= 0.5) && n.type !== 'group') push(issues, n, 'layout/collapsed', `size is ${n.width}×${n.height}`, 'give it a fixed size or content to hug');

  if (parent?.type === 'frame' && parent.layout === 'none' && (n.sizing.horizontal === 'fill' || n.sizing.vertical === 'fill')) {
    push(issues, n, 'layout/fill-no-parent', 'fill sizing has no effect: parent has no auto-layout', 'set parent layout to row/column or use fixed sizing');
  }

  // Intentional bleeds (text, shapes, images, SVG groups) set absolute: true; a floating UI frame is never meant to be sliced by a clipping backdrop.
  if (!(n.absolute && n.type !== 'frame')) {
    const clipper = clippingAncestor(doc, n, parent);
    if (clipper) {
      const { overflowX, overflowY } = clipper;
      const axis = overflowX && overflowY ? 'horizontally and vertically' : overflowX ? 'horizontally' : 'vertically';
      const remedy = n.absolute && n.type === 'frame'
        ? `move "${n.name}" inside "${clipper.frame.name}", or set clip: false on "${clipper.frame.name}" so the floating frame is not cropped`
        : 'resize the parent, use hug sizing, or move the node inside; if the crop is intended (a bleed off the edge), set absolute: true';
      push(issues, n, 'layout/clipped', `clipped by "${clipper.frame.name}" (${axis})`, remedy);
    }
  }

  const ink = n.type === 'text' && n.fills[0] ? paintColor(n.fills[0]) : null;
  if (ink && parent) {
    const back = backdrop(doc, n, parent);
    if (back && n.type === 'text') {
      const ratio = contrastRatio(ink, back.color);
      const large = n.fontSize >= 24 || (n.fontSize >= 18.5 && n.fontWeight >= 700);
      if (ratio < (large ? 3 : 4.5)) push(issues, n, 'a11y/contrast', `contrast ${ratio.toFixed(2)}:1 on "${back.name}" is below WCAG AA`, 'darken/lighten the text or the background');
    }
  }

  // Frosted glass only shows through a see-through fill.
  if (hasVisual(n) && n.effects.some((e) => e.visible && e.type === 'background-blur' && e.radius > 0)) {
    const fills = n.fills.filter((f) => f.visible);
    const solid = fills.some((f) => f.type === 'image' || (paintColor(f)?.a ?? 0) >= 0.95);
    if (!fills.length || solid) push(issues, n, 'effect/blur-hidden', fills.length ? 'background-blur is hidden behind an opaque fill' : 'background-blur has no fill to show through', 'give it a translucent fill, e.g. fills: ["#ffffff26"] (dark glass "#0b0b0e66"), and keep something behind it');
  }
  if (n.type === 'frame' && n.wrap > 0 && n.layout === 'none') push(issues, n, 'layout/grid-no-layout', `wrap ${n.wrap} has no effect: layout is "none"`, 'set layout "row" (columns) or "column" (rows), or use columns: N');

  if (parent?.type === 'page' && n.type === 'frame' && isContainer(parent)) {
    for (const otherId of parent.children) {
      if (otherId === n.id) continue;
      const o = doc.get(otherId);
      if (!o || !o.visible || o.type !== 'frame' || otherId < n.id) continue;
      if (n.x < o.x + o.width && n.x + n.width > o.x && n.y < o.y + o.height && n.y + n.height > o.y) {
        push(issues, n, 'layout/overlap-frames', `top-level frame overlaps "${o.name}"`, 'move it to empty space (findEmptySpace)');
      }
    }
  }
}

/**
 * What a text node is read against: the topmost solid shape drawn before it (an earlier sibling, or a
 * layer inside one) under its centre, else its parent's fill. A sticker or card behind the text counts.
 */
function backdrop(doc: ArchaDocument, n: Node, parent: Node): { color: Color; name: string } | null {
  const b = doc.worldBounds(n.id);
  const cx = b.x + b.width / 2, cy = b.y + b.height / 2;
  // A picture fill makes the backdrop unknown: the topmost visible paint decides, a photo stops the search.
  const solid = (m: Node): { color: Color } | undefined => {
    if (!hasVisual(m) || m.type === 'text' || !m.visible || m.opacity < 0.5) return undefined;
    const top = m.fills.filter((f) => f.visible).reverse().find((f) => f.type === 'image' || (paintColor(f)?.a ?? 0) >= 0.5);
    const c = top ? paintColor(top) : null;
    return c ? { color: c } : undefined;
  };
  const under = (m: Node) => { const r = doc.worldBounds(m.id); return cx >= r.x && cx <= r.x + r.width && cy >= r.y && cy <= r.y + r.height; };
  const siblings = isContainer(parent) ? parent.children : [];
  for (let i = siblings.indexOf(n.id) - 1; i >= 0; i--) {
    const s = doc.get(siblings[i]!);
    if (!s || !s.visible || !under(s)) continue;
    // Inside a sibling, the last (topmost) solid layer under the centre wins.
    let hit: { color: Color; name: string } | null = null;
    for (const m of doc.walk(s.id)) { const f = solid(m); if (f && under(m)) hit = { color: f.color, name: m.name }; }
    if (hit) return hit;
  }
  const f = solid(parent);
  return f ? { color: f.color, name: parent.name } : null;
}

/** First ancestor frame with `clip: true` that cuts `n`, walking through unclipped containers. */
function clippingAncestor(doc: ArchaDocument, n: Node, parent: Node | undefined): { frame: Node; overflowX: boolean; overflowY: boolean } | null {
  if (!parent || parent.type === 'page') return null;
  // Fast exact check against immediate parent when it clips directly.
  if (parent.type === 'frame' && parent.clip) {
    const overflowX = n.x < -0.5 || n.x + n.width > parent.width + 0.5;
    const overflowY = n.y < -0.5 || n.y + n.height > parent.height + 0.5;
    return overflowX || overflowY ? { frame: parent, overflowX, overflowY } : null;
  }
  if (n.rotation !== 0) return null;
  const nb = doc.worldBounds(n.id);
  for (let anc: Node | undefined = parent; anc && anc.type !== 'page'; anc = anc.parentId ? doc.get(anc.parentId) : undefined) {
    if (anc.rotation !== 0 || (anc.absolute && anc.type !== 'frame')) return null;
    if (anc.type === 'frame' && anc.clip) {
      const ab = doc.worldBounds(anc.id);
      const overflowX = nb.x < ab.x - 0.5 || nb.x + nb.width > ab.x + ab.width + 0.5;
      const overflowY = nb.y < ab.y - 0.5 || nb.y + nb.height > ab.y + ab.height + 0.5;
      return overflowX || overflowY ? { frame: anc, overflowX, overflowY } : null;
    }
  }
  return null;
}
