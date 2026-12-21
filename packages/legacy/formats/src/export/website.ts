import type { ArchaDocument } from '@archa/core';
import { colorToHex, type Node } from '@archa/schema';
import { buildTree, cssRulesOf, esc, fontsOf, newExportState, printTree, slug, type El, type ExportFile } from './html';

/*
 * Frames → a static website (blueprint RENDERING/06). Built on the same element tree as the HTML export:
 * one page per frame group, one shared stylesheet, pictures copied into assets/ by the caller. Frames that
 * share a base name and differ in width ("Home" 1440 + "Home Mobile" 390) are one page with breakpoints:
 * each variant shows between the midpoints of its neighbours' widths. A page narrower than its design scales
 * down as a whole (zoom), so absolutely placed layers keep their places at any window width.
 */

export type WebsitePage = { file: string; title: string; variants: Array<{ id: string; name: string; width: number; height: number; minWidth: number; maxWidth: number | null }> };
export type WebsiteAsset = { src: string; path: string; maxWidth: number; maxHeight: number };
export type WebsiteExport = {
  files: ExportFile[];
  pages: WebsitePage[];
  /** Pictures the caller copies (and may shrink to maxWidth × maxHeight × 2): `src` as in the document → `path` in the site. */
  assets: WebsiteAsset[];
  /** Web fonts the pages use; the caller writes assets/fonts.css (local files, or an @import of `googleCss`). */
  fonts: Array<{ family: string; weights: number[] }>;
  googleCss: string | null;
};

const VARIANT_WORDS = /[\s\-—–_·|/()[\]]*(?:desktop|laptop|tablet|ipad|mobile|phone|iphone|android|small|medium|large|xl|lg|md|sm|xs|@?\d{3,4}\s*(?:px|w)?)\s*[)\]]?$/i;

/** "Home — Mobile 390" → "home": the name frames of one page share. */
export function pageBaseName(name: string): string {
  let n = name.trim();
  for (let i = 0; i < 4; i++) { const next = n.replace(VARIANT_WORDS, '').trim(); if (next === n) break; n = next; }
  return (n || name).toLowerCase().replace(/\s+/g, ' ');
}

/** Frames in reading order → pages: same base name = one page; its widest frame is the default variant. */
export function websitePages(doc: ArchaDocument, ids: string[]): WebsitePage[] {
  const groups = new Map<string, Node[]>();
  for (const id of ids) {
    const n = doc.require(id);
    const key = pageBaseName(n.name);
    groups.set(key, [...(groups.get(key) ?? []), n]);
  }
  const used = new Set<string>();
  return [...groups.values()].map((frames, gi) => {
    const sorted = [...frames].sort((a, b) => b.width - a.width);
    // Distinct widths only: two frames of the same width are not breakpoints of each other.
    const variants = sorted.filter((f, i) => i === 0 || f.width < sorted[i - 1]!.width - 1);
    const base = slug(variants[0]!.name.replace(VARIANT_WORDS, '')) || 'page';
    let file = gi === 0 ? 'index.html' : `${base === 'index' ? 'page' : base}.html`;
    for (let k = 2; used.has(file); k++) file = `${base}-${k}.html`;
    used.add(file);
    return {
      file, title: variants[0]!.name.replace(VARIANT_WORDS, '').trim() || variants[0]!.name,
      variants: variants.map((f, i) => {
        const wider = variants[i - 1], narrower = variants[i + 1];
        return {
          id: f.id, name: f.name, width: f.width, height: f.height,
          minWidth: narrower ? Math.round((f.width + narrower.width) / 2) : 0,
          maxWidth: wider ? Math.round((f.width + wider.width) / 2) - 1 : null,
        };
      }),
    };
  });
}

/** Page background: the root frame's top solid fill, so wide windows continue the design's ground. */
function groundOf(n: Node): string | null {
  const f = ('fills' in n ? n.fills : []).filter((p) => p.visible).at(-1);
  return f?.type === 'solid' ? colorToHex(f.color, true) : null;
}

const FIT_SCRIPT = `<script>
(function () {
  function fit() {
    document.querySelectorAll('[data-archa-width]').forEach(function (el) {
      if (el.offsetParent === null && getComputedStyle(el).display === 'none') return;
      var w = Number(el.getAttribute('data-archa-width'));
      var z = Math.min(1, document.documentElement.clientWidth / w);
      el.style.zoom = z < 0.999 ? String(z) : '';
    });
  }
  fit();
  addEventListener('resize', fit);
})();
</script>`;

export function exportWebsite(doc: ArchaDocument, ids: string[], opts: { siteName: string; assetPath: (src: string) => string | null }): WebsiteExport {
  const pages = websitePages(doc, ids);
  const st = newExportState();
  const assets = new Map<string, WebsiteAsset>();
  const files: ExportFile[] = [];
  const pageTrees: Array<{ page: WebsitePage; trees: Array<{ v: WebsitePage['variants'][number]; tree: El; ground: string | null }> }> = [];
  for (const page of pages) {
    const trees = page.variants.map((v) => {
      const n = doc.require(v.id);
      const tree = buildTree(doc, st, n, (src, node) => {
        const path = opts.assetPath(src);
        if (!path) return src;
        const a = assets.get(src) ?? { src, path, maxWidth: 0, maxHeight: 0 };
        a.maxWidth = Math.max(a.maxWidth, Math.ceil(node.width));
        a.maxHeight = Math.max(a.maxHeight, Math.ceil(node.height));
        assets.set(src, a);
        return path;
      });
      if (!tree) throw new Error(`"${n.name}" is hidden — nothing to export`);
      tree.attrs += ` data-archa-width="${Math.round(v.width)}"`;
      return { v, tree, ground: groundOf(n) };
    });
    pageTrees.push({ page, trees });
  }

  // One stylesheet for the site; per-variant visibility rules come after the element rules.
  const rules = cssRulesOf(st, pageTrees.flatMap((p) => p.trees.map((t) => t.tree)));
  rules.push('html, body { margin: 0; }', 'body { overflow-x: hidden; }', '[data-archa-width] { margin: 0 auto; }', '.archa-page a { color: inherit; text-decoration: inherit; }');
  for (const { trees } of pageTrees) {
    if (trees.length < 2) continue;
    for (const { v, tree } of trees) {
      const q = [v.minWidth ? `(min-width: ${v.minWidth}px)` : '', v.maxWidth !== null ? `(max-width: ${v.maxWidth}px)` : ''].filter(Boolean).join(' and ');
      rules.push(`.${tree.cls} { display: none; }`, `@media ${q} {\n  .${tree.cls} { display: block; }\n}`);
    }
  }
  files.push({ path: 'styles.css', data: `${rules.join('\n\n')}\n` });

  const fonts = fontsOf(st);
  const googleCss = fonts.length ? `https://fonts.googleapis.com/css2?${fonts.map((f) => `family=${encodeURIComponent(f.family).replace(/%20/g, '+')}:wght@${f.weights.join(';')}`).join('&')}&display=swap` : null;
  for (const { page, trees } of pageTrees) {
    const ground = trees[0]!.ground;
    const head = [
      '<meta charset="utf-8">',
      '<meta name="viewport" content="width=device-width, initial-scale=1">',
      `<title>${esc(page.title === opts.siteName || pages.length === 1 ? page.title : `${page.title} · ${opts.siteName}`)}</title>`,
      ...(fonts.length ? ['<link rel="stylesheet" href="assets/fonts.css">'] : []),
      '<link rel="stylesheet" href="styles.css">',
      ...(ground ? [`<style>body { background: ${ground}; }</style>`] : []),
    ];
    const body = trees.map((t) => printTree(t.tree, 1)).join('\n');
    files.push({ path: page.file, data: `<!doctype html>\n<html lang="en">\n<head>\n  ${head.join('\n  ')}\n</head>\n<body>\n<main class="archa-page">\n${body}\n</main>\n${FIT_SCRIPT}\n</body>\n</html>\n` });
  }
  return { files, pages, assets: [...assets.values()], fonts, googleCss };
}
