import { mkdir, writeFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';
import { basename, dirname, extname, isAbsolute, join } from 'node:path';
import { ArchaDocument, DocumentError } from '@archa/core';
import { exportHtml, exportHtmlPages, exportHtmlStandalone, exportSvg, exportWebsite } from '@archa/formats';
import { assetFile, inlineData } from '@archa/protocol/node';
import { pdfEstimate } from '../pdf-estimate';
import type { HostContext } from '../context';
import type { Routes } from '../router';

/* Export panel: files, standalone page HTML and code (blueprint RENDERING/03, DESIGN_SYSTEM). */


export function exportRoutes(ctx: HostContext): Routes {
  /** Exported files stand alone: asset images are inlined, then the HTML exporter writes its own copies. */
  const standalone = (docId: string) => {
    const s = ctx.session(docId);
    return new ArchaDocument(inlineData(ctx.assetDir(s), s.doc.toData()), s.revision);
  };
  return {
    'export.save': async ({ docId, nodeId, format, path, image }) => {
      if (!isAbsolute(path)) throw new DocumentError('VALIDATION', 'path: Export path must be absolute');
      const doc = standalone(docId);
      if (format === 'png' || format === 'jpg') {
        if (!image) throw new DocumentError('VALIDATION', `${format.toUpperCase()} export needs the rendered image`);
        await writeFile(path, Buffer.from(image, 'base64'));
        return { files: [path] };
      }
      if (format === 'svg') {
        await writeFile(path, exportSvg(doc, nodeId));
        return { files: [path] };
      }
      // HTML: the page goes where the person chose; its CSS and image assets go next to it.
      const dir = dirname(path);
      const files = exportHtml(doc, nodeId, { style: format === 'tailwind' ? 'tailwind' : 'css', name: basename(path, extname(path)) });
      const written: string[] = [];
      for (const f of files) {
        const target = join(dir, f.path);
        await mkdir(dirname(target), { recursive: true });
        await writeFile(target, f.data);
        written.push(target);
      }
      return { files: written };
    },
    'export.page': ({ docId, nodeId }) => {
      const n = ctx.session(docId).doc.require(nodeId);
      return { html: exportHtmlStandalone(standalone(docId), nodeId), width: n.width, height: n.height };
    },
    // PDF: asset images stay files on disk (file:// URLs), so nothing is base64-inlined or copied per page.
    'export.pdfSource': ({ docId, nodeIds }) => {
      const s = ctx.session(docId);
      const dir = ctx.assetDir(s);
      return exportHtmlPages(s.doc, nodeIds, { resolveAsset: (src) => { const f = assetFile(dir, src); return f ? pathToFileURL(f).href : src; } });
    },
    'export.pdfEstimate': ({ docId, nodeIds }) => {
      const s = ctx.session(docId);
      return pdfEstimate(s.doc, nodeIds, ctx.assetDir(s));
    },
    // Website: pages and stylesheet as text; pictures are listed (source file → site path) for main to copy and shrink.
    'export.websiteSource': ({ docId, nodeIds, siteName }) => {
      const s = ctx.session(docId);
      const dir = ctx.assetDir(s);
      const from = new Map<string, string>();
      const used = new Set<string>();
      const site = exportWebsite(s.doc, nodeIds, {
        siteName: siteName ?? s.doc.meta.name,
        assetPath: (src) => {
          const file = assetFile(dir, src) ?? (src.startsWith('data:') ? src : null);
          if (!file) return null; // http(s) pictures stay links
          const known = [...from].find(([, f]) => f === file)?.[0];
          if (known) return known;
          const stem = (file.startsWith('data:') ? `image.${/^data:image\/(\w+)/.exec(file)?.[1] ?? 'png'}` : basename(file)).replace(/[^A-Za-z0-9._-]+/g, '-');
          let path = `assets/images/${stem}`;
          for (let k = 2; used.has(path); k++) path = `assets/images/${stem.replace(/(\.[^.]+)?$/, `-${k}$1`)}`;
          used.add(path);
          from.set(path, file);
          return path;
        },
      });
      return {
        files: site.files.map((f) => ({ path: f.path, data: String(f.data) })),
        assets: site.assets.map((a) => ({ from: from.get(a.path) ?? a.src, path: a.path, maxWidth: a.maxWidth, maxHeight: a.maxHeight })),
        fonts: site.fonts, googleCss: site.googleCss, pages: site.pages,
      };
    },
    'export.code': ({ docId, nodeId, style }) => {
      const s = ctx.session(docId);
      if (style === 'css') return { code: exportHtmlStandalone(s.doc, nodeId) };
      const [page] = exportHtml(s.doc, nodeId, { style: 'tailwind', inlineAssets: true });
      return { code: String(page!.data) };
    },
  };
}
