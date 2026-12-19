import { readFile, stat } from 'node:fs/promises';
import { extname, isAbsolute } from 'node:path';
import { ProviderError } from './types';

/* Picture helpers for the image capability: pixel size from a file header, and reference inputs as data: URLs. */

const MIME: Record<string, string> = { '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.webp': 'image/webp', '.gif': 'image/gif' };
const MAX_REFERENCE = 20 * 1024 * 1024;

/** Width × height from PNG / JPEG / WebP / GIF bytes; null when unknown. Never decodes pixels. */
export function imageSize(buf: Buffer): { width: number; height: number } | null {
  if (buf.length > 24 && buf.readUInt32BE(0) === 0x89504e47) return { width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) };
  if (buf.length > 10 && buf.toString('ascii', 0, 3) === 'GIF') return { width: buf.readUInt16LE(6), height: buf.readUInt16LE(8) };
  if (buf.length > 30 && buf.toString('ascii', 0, 4) === 'RIFF' && buf.toString('ascii', 8, 12) === 'WEBP') {
    const chunk = buf.toString('ascii', 12, 16);
    if (chunk === 'VP8X') return { width: 1 + buf.readUIntLE(24, 3), height: 1 + buf.readUIntLE(27, 3) };
    if (chunk === 'VP8L') { const b = buf.readUInt32LE(21); return { width: 1 + (b & 0x3fff), height: 1 + ((b >> 14) & 0x3fff) }; }
    if (chunk === 'VP8 ') return { width: buf.readUInt16LE(26) & 0x3fff, height: buf.readUInt16LE(28) & 0x3fff };
  }
  if (buf.length > 4 && buf[0] === 0xff && buf[1] === 0xd8) {
    let i = 2;
    while (i + 9 < buf.length) {
      if (buf[i] !== 0xff) { i++; continue; }
      const marker = buf[i + 1]!;
      // SOF0..SOF15 except DHT (C4), JPG (C8) and DAC (CC) carry the frame size.
      if (marker >= 0xc0 && marker <= 0xcf && marker !== 0xc4 && marker !== 0xc8 && marker !== 0xcc) return { width: buf.readUInt16BE(i + 7), height: buf.readUInt16BE(i + 5) };
      i += 2 + buf.readUInt16BE(i + 2);
    }
  }
  return null;
}

export function dataUrlBytes(url: string): Buffer {
  const comma = url.indexOf(',');
  return Buffer.from(url.slice(comma + 1), url.slice(0, comma).includes(';base64') ? 'base64' : 'utf8');
}

/** A reference picture for the model: data: URLs pass through, absolute file paths are read (≤ 20 MB). */
export async function referenceDataUrl(ref: string): Promise<string> {
  if (ref.startsWith('data:image/')) return ref;
  if (!isAbsolute(ref)) throw new ProviderError('UNSUPPORTED', `reference must be a data: URL or an absolute file path (got "${ref.slice(0, 80)}")`);
  const mime = MIME[extname(ref).toLowerCase()];
  if (!mime) throw new ProviderError('UNSUPPORTED', `reference ${ref}: use PNG, JPEG, WebP or GIF`);
  const s = await stat(ref).catch(() => null);
  if (!s?.isFile()) throw new ProviderError('UNSUPPORTED', `reference ${ref}: no such file`);
  if (s.size > MAX_REFERENCE) throw new ProviderError('UNSUPPORTED', `reference ${ref}: larger than 20 MB`);
  return `data:${mime};base64,${(await readFile(ref)).toString('base64')}`;
}
