import { z } from 'zod';

/* ----------------------------------------------------------------------------
 * `capture` and `import_capture` (blueprint BROWSER/05): a web page read into files an agent designs from
 * (rendered HTML, CSS, assets, exact copy, tokens, full-page and per-section screenshots at desktop and
 * mobile width), and that capture turned into canvas layers. The capture runs in the app's main process;
 * the core host copies it into the document's <name>-data/reference/ and answers the tools.
 * ------------------------------------------------------------------------- */

export const CAPTURE_VIEWPORTS = {
  desktop: { width: 1440, height: 900, mobile: false },
  mobile: { width: 390, height: 844, mobile: true },
} as const;
export type CaptureViewportName = keyof typeof CAPTURE_VIEWPORTS;

/** The page a URL means, for the cache: scheme and host lowercased, no #fragment, no trailing slash. */
export function normalizeCaptureUrl(url: string): string {
  const raw = url.trim();
  const u = new URL(/^[a-z][a-z0-9+.-]*:\/\//i.test(raw) ? raw : `https://${raw}`);
  if (u.protocol !== 'http:' && u.protocol !== 'https:') throw new Error('capture takes an http(s) URL');
  u.hash = '';
  return u.href.replace(/\/$/, '');
}

/** Cache folder name of a URL: readable host + a short hash of the whole address. */
export function captureKey(url: string): string {
  const n = normalizeCaptureUrl(url);
  let h = 0x811c9dc5;
  for (let i = 0; i < n.length; i++) { h ^= n.charCodeAt(i); h = Math.imul(h, 0x01000193) >>> 0; }
  const host = new URL(n).host.replace(/[^a-z0-9.-]+/gi, '-').slice(0, 40);
  return `${host}-${h.toString(36)}`;
}

export type CaptureSection = { i: number; name: string; tag: string; path: string; y: number; h: number; shot: string; copy: number };
export type CaptureView = { width: number; height: number; full: string[]; tileHeight: number; sections: CaptureSection[]; background: string };
export type CaptureToken = {
  colors: Array<{ use: string; hex: string; weight: number }>;
  background: string; text: string | null;
  fonts: Array<{ family: string; weight: number; chars: number }>;
  typeScale: Array<{ size: number; chars: number }>;
  containers: Array<{ width: number; uses: number }>;
  radii: Array<{ radius: number; uses: number }>;
  gaps: Array<{ gap: number; uses: number }>;
  cssVariables: Record<string, string>;
};
export type CaptureManifest = {
  url: string; finalUrl: string; title: string; description?: string; lang?: string;
  capturedAt: string; cached?: boolean;
  ms: { desktop: number; mobile: number; assets: number; total: number };
  viewports: Record<CaptureViewportName, CaptureView>;
  tokens: CaptureToken;
  fonts: Array<{ family: string; weight: string; style: string; files: string[] }>;
  /** Page URL → file inside the capture folder. */
  assets: Array<{ url: string; file: string }>;
  stylesheets: string[];
  truncated: boolean;
};

/** What the core host asks the main process for; the files land in `paths.capture(captureKey(url))`. */
export const captureRequestSchema = z.object({ url: z.string().min(1).max(4000), refresh: z.boolean().optional() });
export type CaptureRequest = z.infer<typeof captureRequestSchema>;

export const CAPTURE_PARTS = ['overview', 'section', 'copy', 'tokens', 'html', 'css', 'layout'] as const;

export const captureInputShape = {
  url: z.string().min(1).max(4000).describe('Page to capture: https://…, or a domain'),
  section: z.number().int().min(1).max(200).optional().describe('1-based section: its desktop + mobile screenshots, exact copy and HTML'),
  part: z.enum(CAPTURE_PARTS).optional().describe('overview (default) | section | copy (all exact text) | tokens | html (rendered DOM) | css (all stylesheets) | layout (box tree JSON)'),
  viewport: z.enum(['desktop', 'mobile']).optional().describe('For html / layout: which width (default desktop)'),
  offset: z.number().int().min(0).optional().describe('For html / css / layout: character offset of the next page of text'),
  refresh: z.boolean().optional().describe('Capture again instead of using the cached copy (cache: 24 h)'),
};

export const importCaptureInputShape = {
  url: z.string().min(1).max(4000).describe('A page you captured (captures it first when needed)'),
  section: z.number().int().min(1).max(200).optional().describe('1-based section to import; default the whole page'),
  viewport: z.enum(['desktop', 'mobile']).optional().describe('Which width to import (default desktop)'),
  x: z.number().optional(), y: z.number().optional(),
  name: z.string().max(200).optional().describe('Frame name (default: page title + section)'),
};

export const CAPTURE_TOOL_DOC = `Read a web page completely before designing from it or rebuilding it. Loads the URL in hidden desktop (1440) and mobile (390) windows in parallel, scrolls it so lazy content loads, and saves: rendered HTML (DOM after JS), all CSS, fonts and pictures (downloaded), design tokens (colours by use, fonts, type scale, container widths, radii, gaps, CSS variables), the exact copy of every section, and full-page + per-section screenshots. Cached per URL (24 h) and copied into this document's <name>-data/reference/<site>/.
Call it first with just url: you get the section list, tokens and copy, plus the full-page screenshots. Then section: n for one section's screenshots (desktop + mobile), exact copy and HTML; part: "html" | "css" | "layout" (paged with offset) for source.
Rebuild loop: capture → import_capture (exact layers, 1:1) or build it yourself → compare(node, <the section PNG path from the reply>) → fix the worst regions.`;

export const IMPORT_CAPTURE_DOC = 'Turn a captured web page (or one section of it) into canvas layers 1:1: every visible box becomes a frame with its fills, borders, radius and shadows, text keeps its exact copy, font, size, weight, line height and colour, pictures come from the downloaded files, inline SVG becomes vectors. Absolutely placed (no auto layout). Replies like execute (ids, screenshot). Import one section at a time for big pages.';
