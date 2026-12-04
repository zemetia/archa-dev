import { cpSync, existsSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { DocumentError } from '@archa/core';
import { captureToNodes, matchFontFamily, type CaptureBox } from '@archa/formats';
import { BUNDLED_FONT_FAMILIES, captureKey, normalizeCaptureUrl, type CaptureManifest, type CaptureRequest, type CaptureViewportName } from '@archa/protocol';
import { docPaths, INLINE_BUDGET } from '@archa/protocol/node';
import type { AgentExecutor } from '@archa/mcp';
import type { Connection, HostContext } from '../context';
import type { Routes } from '../router';

/*
 * `capture` and `import_capture` (blueprint BROWSER/05). The main process loads the page and writes the capture
 * into its cache folder; this module copies it into the document's <name>-data/reference/web/<site>/ (so the
 * document keeps its reference), answers in text + inline screenshots, and turns the layout into layers.
 */

/** The app's main process captures; a headless host has none. */
export type CaptureBridge = (req: CaptureRequest) => Promise<{ manifest: CaptureManifest; dir: string }>;
const noCapture: CaptureBridge = () => Promise.reject(new Error('capture needs the ArchaDev app (it loads the page in Chromium); a headless archa mcp has no browser.'));

const PAGE_CHARS = 30_000;
const OVERVIEW_COPY = 7_000;
type Image = { data: string; mime: 'image/png' | 'image/jpeg'; label: string };

const pad = (i: number) => String(i).padStart(2, '0');
const read = (dir: string, file: string) => { try { return readFileSync(join(dir, file), 'utf8'); } catch { return null; } };
const json = <T>(dir: string, file: string): T | null => { const t = read(dir, file); return t ? (JSON.parse(t) as T) : null; };
const slash = (p: string) => p.replace(/\\/g, '/');

/** An image file as inline content when it fits the reply budget (else only its path is named). */
function inline(dir: string, file: string, label: string, budget: { left: number }): Image | null {
  const path = join(dir, file);
  if (!existsSync(path)) return null;
  const size = statSync(path).size;
  if (size * 1.37 > budget.left) return null;
  budget.left -= size * 1.37;
  return { data: readFileSync(path).toString('base64'), mime: file.endsWith('.jpg') ? 'image/jpeg' : 'image/png', label };
}

function page(text: string, offset = 0, what: string): string {
  const part = text.slice(offset, offset + PAGE_CHARS);
  const next = offset + PAGE_CHARS < text.length ? `\n\n[${what}: characters ${offset}–${offset + part.length} of ${text.length}. Next: offset ${offset + PAGE_CHARS}]` : `\n\n[${what}: end, ${text.length} characters]`;
  return part + next;
}

type CopyItem = { tag: string; text: string; href?: string };
const copyLines = (items: CopyItem[]) => items.map((c) => `  ${c.tag}: ${c.text}${c.href ? ` → ${c.href}` : ''}`).join('\n');

export function captureRoutes(ctx: HostContext, executor: (conn: Connection) => AgentExecutor, bridge: CaptureBridge = noCapture): Routes {
  /** Capture (or the cached one), copied into the document's reference folder; returns that folder. */
  const ensure = async (docId: string | undefined, url: string, refresh?: boolean) => {
    const s = ctx.session(docId);
    let target: string;
    try { target = normalizeCaptureUrl(url); } catch (e) { throw new DocumentError('VALIDATION', (e as Error).message); }
    const { manifest, dir } = await bridge({ url: target, refresh });
    const dest = join(docPaths(ctx.dataDir(s)).reference(), 'web', captureKey(target));
    const copied = json<CaptureManifest>(dest, 'manifest.json');
    if (!copied || copied.capturedAt !== manifest.capturedAt) cpSync(dir, dest, { recursive: true, force: true });
    return { s, manifest, dir: dest };
  };

  return {
    'agent.capture': async ({ docId, url, section, part, viewport, offset, refresh }, conn) => {
      const { s, manifest: m, dir } = await ensure(docId, url, refresh);
      const vp: CaptureViewportName = viewport ?? 'desktop';
      const how = m.cached ? 'from the cache' : `in ${(m.ms.total / 1000).toFixed(1)} s (desktop ${(m.ms.desktop / 1000).toFixed(1)} s · mobile ${(m.ms.mobile / 1000).toFixed(1)} s · assets ${(m.ms.assets / 1000).toFixed(1)} s, in parallel)`;
      ctx.log(s.id, conn.author, 'capture', `Capture ${m.finalUrl}${section ? ` · section ${section}` : part && part !== 'overview' ? ` · ${part}` : ''}`, [], conn.client.runId);
      const images: Image[] = [];
      const budget = { left: INLINE_BUDGET };
      const desk = m.viewports.desktop, mob = m.viewports.mobile;

      const kind = section ? (part && part !== 'overview' && part !== 'section' ? part : 'section') : part ?? 'overview';
      if (kind === 'section') {
        const i = (section ?? 1) - 1;
        const d = desk.sections[i], mo = mob.sections.find((x) => x.path === d?.path) ?? mob.sections[i];
        if (!d) throw new DocumentError('VALIDATION', `section ${section}: the page has ${desk.sections.length} sections (1–${desk.sections.length})`);
        const copy = json<Array<{ section: number; name: string; items: CopyItem[] }>>(dir, 'copy.json')?.[i]?.items ?? [];
        const html = read(dir, `sections/desktop-${pad(i + 1)}.html`) ?? '';
        const shotD = inline(dir, d.shot, `Section ${i + 1} "${d.name}" · desktop ${desk.width}px`, budget);
        const shotM = mo ? inline(dir, mo.shot, `Section ${i + 1} · mobile ${mob.width}px`, budget) : null;
        for (const im of [shotD, shotM]) if (im) images.push(im);
        const text = [
          `Section ${i + 1}/${desk.sections.length} "${d.name}" of ${m.finalUrl}`,
          `Desktop: y ${d.y}–${d.y + d.h} (${desk.width}×${d.h}) · ${slash(join(dir, d.shot))}${shotD ? '' : ' (too large to show inline: open the file)'}`,
          mo ? `Mobile: y ${mo.y}–${mo.y + mo.h} (${mob.width}×${mo.h}) · ${slash(join(dir, mo.shot))}` : 'Mobile: this section is hidden at mobile width.',
          `Element: ${d.tag} · ${d.path}`,
          '',
          `Exact copy (${copy.length} items, in page order — use it word for word):`,
          copyLines(copy) || '  (no text)',
          '',
          `HTML (rendered DOM, ${html.length} chars):`,
          html.length > 12_000 ? `${html.slice(0, 12_000)}\n[… capture { url, section: ${section}, part: "html" } pages the rest]` : html,
          '',
          `Next: import_capture { url, section: ${i + 1} } for exact layers; compare(node, "${slash(join(dir, d.shot))}") after building.`,
        ].join('\n');
        return { text, images };
      }
      if (kind === 'copy') {
        const all = json<Array<{ section: number; name: string; items: CopyItem[] }>>(dir, 'copy.json') ?? [];
        return { text: page(all.map((c) => `[${c.section + 1}] ${c.name}\n${copyLines(c.items)}`).join('\n\n'), offset, 'copy'), images };
      }
      if (kind === 'tokens') return { text: JSON.stringify({ tokens: m.tokens, fonts: m.fonts }, null, 1), images };
      if (kind === 'html') {
        const file = section ? `sections/desktop-${pad(section)}.html` : vp === 'mobile' ? 'page-mobile.html' : 'page.html';
        return { text: `${slash(join(dir, file))}\n${page(read(dir, file) ?? '', offset, 'html')}`, images };
      }
      if (kind === 'css') return { text: `${slash(join(dir, 'styles.css'))}\n${page(read(dir, 'styles.css') ?? '', offset, 'css')}`, images };
      if (kind === 'layout') return { text: `${slash(join(dir, `layout-${vp}.json`))}\n${page(read(dir, `layout-${vp}.json`) ?? '', offset, 'layout')}`, images };

      // Overview: what the page is, its tokens, its sections and their copy, and the two full-page previews.
      const t = m.tokens;
      const known = BUNDLED_FONT_FAMILIES.map((f) => f.family);
      const fonts = [...new Set(t.fonts.map((f) => f.family))].map((f) => `${f} ${t.fonts.filter((x) => x.family === f).map((x) => x.weight).join('/')}${matchFontFamily(f, known) !== f ? ` (= bundled "${matchFontFamily(f, known)}")` : ''}`);
      const colors = (use: string) => t.colors.filter((c) => c.use === use).slice(0, 8).map((c) => c.hex).join(' ');
      const allCopy = json<Array<{ section: number; name: string; items: CopyItem[] }>>(dir, 'copy.json') ?? [];
      let copyText = allCopy.map((c) => `[${c.section + 1}] ${c.items.map((x) => x.text).join(' | ')}`).join('\n');
      if (copyText.length > OVERVIEW_COPY) copyText = `${copyText.slice(0, OVERVIEW_COPY)}\n[… part: "copy" has all of it]`;
      for (const [f, label] of [['desktop-preview.jpg', `Whole page · desktop ${desk.width}×${desk.height} (preview)`], ['mobile-preview.jpg', `Whole page · mobile ${mob.width}×${mob.height} (preview)`]] as const) {
        const im = inline(dir, f, label, budget);
        if (im) images.push(im);
      }
      const text = [
        `Captured ${m.finalUrl} "${m.title}" ${how}.${m.description ? `\n${m.description}` : ''}`,
        `Reference folder: ${slash(dir)}`,
        `  page.html · page-mobile.html (rendered DOM) · styles.css (${m.stylesheets.length} stylesheets + inline) · tokens.json · copy.json · layout-desktop.json · layout-mobile.json · assets/ (${m.assets.length} files) · ${desk.full.join(', ')} · ${mob.full.join(', ')} · sections/`,
        `Desktop ${desk.width}×${desk.height} · mobile ${mob.width}×${mob.height} · page background ${desk.background}${m.truncated ? ' · very large page: the layout tree was cut short' : ''}`,
        '',
        'Tokens:',
        `  backgrounds (by area): ${colors('bg')}`,
        `  text: ${colors('text')}${colors('border') ? ` · borders: ${colors('border')}` : ''}`,
        `  fonts: ${fonts.join(' · ')}`,
        `  type scale: ${t.typeScale.map((x) => x.size).join(' / ')} px`,
        `  containers: ${t.containers.map((c) => c.width).join(', ') || '—'} · radii: ${t.radii.map((r) => r.radius).join(', ') || '—'} · gaps: ${t.gaps.map((g) => g.gap).join(', ') || '—'}`,
        ...(Object.keys(t.cssVariables).length ? [`  CSS variables: ${Object.entries(t.cssVariables).slice(0, 24).map(([k, v]) => `${k}: ${v}`).join('; ')}`] : []),
        '',
        `Sections (${desk.sections.length}) — desktop y · mobile y:`,
        ...desk.sections.map((x, i) => {
          const mo = mob.sections.find((y) => y.path === x.path);
          return `  ${i + 1}. ${x.name} — y ${x.y}–${x.y + x.h}${mo ? ` · mobile ${mo.y}–${mo.y + mo.h}` : ' · hidden on mobile'} · ${x.copy} copy items · ${slash(join(dir, x.shot))}`;
        }),
        '',
        'Exact copy by section:',
        copyText,
        '',
        'Next: capture { url, section: n } for a section\'s desktop + mobile screenshots, copy and HTML · import_capture { url, section: n } for exact layers · part: "css" | "html" | "tokens" | "layout" for source.',
      ].join('\n');
      return { text, images };
    },

    'agent.importCapture': async ({ docId, url, section, viewport, x, y, name }, conn) => {
      const { s, manifest: m, dir } = await ensure(docId, url);
      const vp: CaptureViewportName = viewport ?? 'desktop';
      const view = m.viewports[vp];
      const layout = json<CaptureBox>(dir, `layout-${vp}.json`);
      if (!layout) throw new DocumentError('NOT_FOUND', `The capture of ${m.finalUrl} has no ${vp} layout — capture it again with refresh: true.`);
      let range: { y0: number; y1: number } | undefined;
      let label = m.title || m.finalUrl;
      if (section) {
        const sec = view.sections[section - 1];
        if (!sec) throw new DocumentError('VALIDATION', `section ${section}: the ${vp} capture has ${view.sections.length} sections`);
        range = { y0: sec.y, y1: sec.y + sec.h };
        label = `${label} · ${sec.name}`;
      }
      const files = new Map(m.assets.map((a) => [a.url, join(dir, a.file)]));
      const known = BUNDLED_FONT_FAMILIES.map((f) => f.family);
      const r = captureToNodes(layout, {
        name: name ?? `${label} (${vp})`.slice(0, 200), width: view.width, range, background: view.background,
        fontFor: (f) => matchFontFamily(f, known),
        imageFor: (u) => files.get(u) ?? (/^https?:/.test(u) ? u : null),
      });
      const note = `${r.counts.frames} boxes, ${r.counts.texts} texts, ${r.counts.images} pictures, ${r.counts.vectors} vectors${r.dropped ? `, ${r.dropped} left out (canvas/iframe/empty)` : ''} — from ${m.finalUrl}${section ? ` section ${section}` : ''} at ${view.width}px. Contrast or clipping issues below come from the site itself: keep them for a 1:1 copy`;
      return executor(conn).insertTree(s, r.node, { x, y, note });
    },
  };
}
