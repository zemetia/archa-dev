import { ArchaDocument } from '@archa/core';
import { exportHtml, exportHtmlStandalone, exportSvg } from '@archa/formats';
import { getPlatform } from '@archa/platform';
import type { DocumentData } from '@archa/schema';

/*
 * TAURI-PORT: the Electron core host did `export.save` and `export.code` (packages/host/src/domains/export.ts).
 * Here the same v1 exporters (`@archa/formats`) run on the renderer's mirror of the document, after the
 * `asset:` pictures are inlined (exports stand alone), and Rust writes the files (`write_export_files`).
 */

export type CodeStyle = 'css' | 'tailwind';
export type SaveFormat = 'png' | 'jpg' | 'svg' | 'html' | 'tailwind';

const MIME: Record<string, string> = {
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  gif: 'image/gif',
  webp: 'image/webp',
  svg: 'image/svg+xml',
  avif: 'image/avif',
};

function toBase64(bytes: Uint8Array): string {
  let bin = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) bin += String.fromCharCode(...bytes.subarray(i, i + chunk));
  return btoa(bin);
}

/** A copy of the document whose `asset:` pictures are `data:` URLs, so the export needs no files beside it. */
export async function inlinedDocument(doc: ArchaDocument, docId: string): Promise<ArchaDocument> {
  const data = doc.toData();
  const cache = new Map<string, string>();
  const inline = async (src: string): Promise<string> => {
    if (!src.startsWith('asset:')) return src;
    const hit = cache.get(src);
    if (hit) return hit;
    try {
      const bytes = new Uint8Array(await getPlatform().documents.readAsset(docId, src));
      const ext = src.slice(src.lastIndexOf('.') + 1).toLowerCase();
      const url = `data:${MIME[ext] ?? 'application/octet-stream'};base64,${toBase64(bytes)}`;
      cache.set(src, url);
      return url;
    } catch {
      return src; // Missing file: keep the reference, like v1.
    }
  };
  const nodes: DocumentData['nodes'] = {};
  for (const [id, node] of Object.entries(data.nodes)) {
    const n = { ...node } as Record<string, unknown>;
    if (typeof n.src === 'string') n.src = await inline(n.src);
    if (Array.isArray(n.fills)) {
      n.fills = await Promise.all(
        (n.fills as Array<Record<string, unknown>>).map(async (p) =>
          p?.type === 'image' && typeof p.src === 'string' ? { ...p, src: await inline(p.src) } : p,
        ),
      );
    }
    nodes[id] = n as unknown as DocumentData['nodes'][string];
  }
  return new ArchaDocument({ ...data, nodes }, doc.revision);
}

/** The text of "Copy code": one standalone HTML page (CSS inlined) or the Tailwind page. */
export async function codeFor(doc: ArchaDocument, docId: string, nodeId: string, style: CodeStyle): Promise<string> {
  const standalone = await inlinedDocument(doc, docId);
  if (style === 'css') return exportHtmlStandalone(standalone, nodeId);
  const [page] = exportHtml(standalone, nodeId, { style: 'tailwind', inlineAssets: true });
  return String(page?.data ?? '');
}

const dirOf = (path: string) => path.slice(0, Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/')));
const nameOf = (path: string) => path.slice(Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/')) + 1);
const stemOf = (name: string) => (name.includes('.') ? name.slice(0, name.lastIndexOf('.')) : name);

/** Writes one node as the file the person chose; HTML also writes its CSS and pictures beside it. */
export async function saveNode(
  doc: ArchaDocument,
  docId: string,
  nodeId: string,
  format: SaveFormat,
  path: string,
  image?: string,
): Promise<string[]> {
  const dir = dirOf(path);
  const name = nameOf(path);
  const write = (files: Array<{ path: string; text?: string; base64?: string }>) =>
    getPlatform().archa.writeExportFiles(dir, files);
  if (format === 'png' || format === 'jpg') {
    if (!image) throw new Error(`${format.toUpperCase()} export needs the rendered image`);
    return write([{ path: name, base64: image }]);
  }
  const standalone = await inlinedDocument(doc, docId);
  if (format === 'svg') return write([{ path: name, text: exportSvg(standalone, nodeId) }]);
  const files = exportHtml(standalone, nodeId, { style: format === 'tailwind' ? 'tailwind' : 'css', name: stemOf(name) });
  return write(
    files.map((f) =>
      typeof f.data === 'string' ? { path: f.path, text: f.data } : { path: f.path, base64: toBase64(f.data) },
    ),
  );
}
