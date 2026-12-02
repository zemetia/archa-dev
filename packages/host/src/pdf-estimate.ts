import { readFileSync, statSync } from 'node:fs';
import { extname } from 'node:path';
import { isContainer, type Node } from '@archa/schema';
import type { ArchaDocument } from '@archa/core';
import type { EstimateImage, EstimateInput, ImageFit } from '@archa/protocol';
import { assetFile, imageSize } from '@archa/protocol/node';

/*
 * What the PDF size estimate needs (blueprint RENDERING/05): every visible image with its box, natural
 * size, type and file size — read from file headers, never decoded — plus the area of effects the PDF
 * has to rasterize (layer blurs). The renderer turns it into a number for each setting without asking again.
 */

const MIME: Record<string, string> = { '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.webp': 'image/webp', '.gif': 'image/gif', '.svg': 'image/svg+xml' };
/** Text, vector paths and fonts per visible node, from measured exports (RENDERING/05). */
const BYTES_PER_NODE = 260;

type Info = { mime: string; bytes: number; natural: { w: number; h: number }; alpha: boolean };
const cache = new Map<string, { stamp: string; info: Info | null }>();

function readInfo(buf: Buffer, mime: string): Info | null {
  const size = imageSize(buf);
  if (!size) return null;
  // PNG colour types 4 and 6 carry alpha; a tRNS chunk adds it to the others.
  const alpha = mime === 'image/png' && (buf[25] === 4 || buf[25] === 6 || buf.includes('tRNS', 33, 'latin1'));
  return { mime, bytes: buf.length, natural: { w: size.width, h: size.height }, alpha: alpha || mime === 'image/svg+xml' };
}

function srcInfo(assetDir: string, src: string): Info | null {
  const data = /^data:([^;,]+);base64,(.*)$/s.exec(src);
  if (data) return readInfo(Buffer.from(data[2]!, 'base64'), data[1]!);
  const file = assetFile(assetDir, src);
  if (!file) return null;
  try {
    const st = statSync(file);
    const stamp = `${st.size}:${st.mtimeMs}`;
    const hit = cache.get(file);
    if (hit?.stamp === stamp) return hit.info;
    const info = readInfo(readFileSync(file), MIME[extname(file).toLowerCase()] ?? 'application/octet-stream');
    cache.set(file, { stamp, info });
    return info;
  } catch {
    return null;
  }
}

const FIT: Record<string, ImageFit | null> = { fill: 'fill', fit: 'contain', crop: 'cover', tile: null };

export function pdfEstimate(doc: ArchaDocument, nodeIds: string[], assetDir: string): EstimateInput {
  const images: EstimateImage[] = [];
  let nodes = 0, effectArea = 0;
  const add = (src: string, fit: ImageFit | null, w: number, h: number) => {
    const info = fit ? srcInfo(assetDir, src) : null;
    if (info && w > 0 && h > 0) images.push({ key: src.length > 200 ? `${src.slice(0, 120)}…${src.length}` : src, box: { w, h }, fit: fit!, ...info });
  };
  const visit = (n: Node) => {
    if (!n.visible) return;
    nodes++;
    if (n.type === 'image') add(n.src, FIT[n.fit] ?? 'cover', n.width, n.height);
    if ('fills' in n) for (const f of n.fills) if (f.visible && f.type === 'image') add(f.src, FIT[f.fit] ?? 'cover', n.width, n.height);
    // Chromium rasterizes layer blurs; shadows stay cheap (measured: no raster of note), so they are not counted.
    if ('effects' in n) for (const fx of n.effects) if (fx.visible && fx.type === 'layer-blur' && fx.radius > 0) effectArea += (n.width + 2 * fx.radius) * (n.height + 2 * fx.radius);
    if (isContainer(n)) for (const c of doc.children(n.id)) visit(c);
  };
  for (const id of nodeIds) { const n = doc.get(id); if (n) visit(n); }
  return { images, baseBytes: nodes * BYTES_PER_NODE, effectArea };
}
