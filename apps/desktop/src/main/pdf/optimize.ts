import { createHash } from 'node:crypto';
import { promisify } from 'node:util';
import { deflate, deflateSync } from 'node:zlib';
import { PDFArray, PDFDict, PDFDocument, PDFName, PDFNumber, PDFRawStream, PDFRef, type PDFObject } from 'pdf-lib';
import { imagePlacements, streamBytes } from './content';

/*
 * PDF post-pass (blueprint RENDERING/05), on what Chromium printed:
 *  1. join the pages into one file;
 *  2. dedup — every stream with identical bytes and dictionary is kept once and shared (an image used
 *     on six pages is embedded once);
 *  3. effect rasters (blur, soft shadows: Chromium rasterizes them at 300 dpi) are resampled down to
 *     the effect resolution; rasters we encoded ourselves are recognised by their pixel size and left alone;
 *  4. lossless images are repacked with PNG predictors (Chromium writes plain Flate, often 20–40 % larger),
 *     every stream is Flate-compressed, objects go into object streams with a cross-reference stream;
 *  5. metadata and link annotations are dropped when asked.
 */

export type OptimizeOptions = {
  title?: string;
  stripMetadata: boolean;
  links: boolean;
  /** Target resolution for rasters we did not encode; `abovePct` as for images. */
  effectDpi: number;
  abovePct: number;
  /** "WxH" of every raster we fed the printer — these are already at their planned resolution. */
  knownSizes: Set<string>;
  /** Re-encodes a JPEG raster at a new size (main uses Electron's nativeImage); without it JPEG rasters stay. */
  resizeJpeg?: (bytes: Uint8Array, w: number, h: number) => Uint8Array | null;
};

export type OptimizeReport = { dedupedStreams: number; dedupedBytes: number; resampledRasters: number; resampledBytes: number; repackedBytes: number };

export async function optimizePdf(parts: Uint8Array[], opts: OptimizeOptions): Promise<{ bytes: Uint8Array; report: OptimizeReport }> {
  const doc = await PDFDocument.create({ updateMetadata: false });
  for (const bytes of parts) {
    const src = await PDFDocument.load(bytes, { updateMetadata: false });
    for (const page of await doc.copyPages(src, src.getPageIndices())) doc.addPage(page);
  }
  const report: OptimizeReport = { dedupedStreams: 0, dedupedBytes: 0, resampledRasters: 0, resampledBytes: 0, repackedBytes: 0 };
  dedupe(doc, report);
  resampleEffects(doc, opts, report);
  await repackImages(doc, report);
  compressAll(doc);
  if (!opts.links) dropLinks(doc);
  if (opts.stripMetadata) doc.catalog.delete(PDFName.of('Metadata'));
  else {
    if (opts.title) doc.setTitle(opts.title);
    doc.setCreator('ArchaDev');
    doc.setProducer('ArchaDev');
    doc.setCreationDate(new Date());
  }
  const bytes = await doc.save({ useObjectStreams: true, addDefaultPage: false, objectsPerTick: Number.POSITIVE_INFINITY });
  return { bytes, report };
}

/** Same bytes + same dictionary (minus Length) = one object. Repeats until stable, so an image whose SMask was a duplicate dedups too. */
export function dedupe(doc: PDFDocument, report?: OptimizeReport): number {
  const ctx = doc.context;
  let total = 0;
  for (let pass = 0; pass < 4; pass++) {
    const seen = new Map<string, PDFRef>();
    const replace = new Map<string, PDFRef>();
    for (const [ref, obj] of ctx.enumerateIndirectObjects()) {
      if (!(obj instanceof PDFRawStream)) continue;
      const dict = obj.dict.clone(ctx);
      dict.delete(PDFName.of('Length'));
      const key = createHash('sha1').update(dict.toString()).update(obj.contents).digest('hex');
      const first = seen.get(key);
      if (!first) { seen.set(key, ref); continue; }
      replace.set(ref.toString(), first);
      if (report) { report.dedupedStreams++; report.dedupedBytes += obj.contents.length; }
    }
    if (!replace.size) break;
    total += replace.size;
    const swap = (o: PDFObject | undefined): void => {
      if (o instanceof PDFDict) for (const [k, v] of o.entries()) { if (v instanceof PDFRef) { const r = replace.get(v.toString()); if (r) o.set(k, r); } else swap(v); }
      else if (o instanceof PDFArray) o.asArray().forEach((v, i) => { if (v instanceof PDFRef) { const r = replace.get(v.toString()); if (r) o.set(i, r); } else swap(v); });
      else if (o instanceof PDFRawStream) swap(o.dict);
    };
    for (const [, obj] of ctx.enumerateIndirectObjects()) swap(obj);
    for (const ref of ctx.enumerateIndirectObjects().map(([r]) => r)) if (replace.has(ref.toString())) ctx.delete(ref);
  }
  return total;
}

const num = (d: PDFDict, k: string) => { const v = d.get(PDFName.of(k)); return v instanceof PDFNumber ? v.asNumber() : 0; };

/** Colour channels of an image's colour space (1 gray, 3 RGB), 0 when unsupported. */
function channels(doc: PDFDocument, d: PDFDict): number {
  let cs = d.get(PDFName.of('ColorSpace'));
  if (cs instanceof PDFRef) cs = doc.context.lookup(cs);
  if (cs === PDFName.of('DeviceRGB')) return 3;
  if (cs === PDFName.of('DeviceGray')) return 1;
  if (cs instanceof PDFArray && cs.get(0) === PDFName.of('ICCBased')) {
    const icc = doc.context.lookup(cs.get(1) as PDFRef);
    return icc instanceof PDFRawStream ? num(icc.dict, 'N') : 0;
  }
  return 0;
}

/** Area-average downsample of 8-bit interleaved pixels. */
export function resample(px: Uint8Array, w: number, h: number, c: number, nw: number, nh: number): Uint8Array {
  const out = new Uint8Array(nw * nh * c);
  const fx = w / nw, fy = h / nh;
  const acc = new Float64Array(c);
  for (let y = 0; y < nh; y++) {
    const y0 = y * fy, y1 = y0 + fy;
    for (let x = 0; x < nw; x++) {
      const x0 = x * fx, x1 = x0 + fx;
      acc.fill(0);
      let area = 0;
      for (let sy = Math.floor(y0); sy < Math.min(h, Math.ceil(y1)); sy++) {
        const wy = Math.min(y1, sy + 1) - Math.max(y0, sy);
        for (let sx = Math.floor(x0); sx < Math.min(w, Math.ceil(x1)); sx++) {
          const wgt = wy * (Math.min(x1, sx + 1) - Math.max(x0, sx));
          const o = (sy * w + sx) * c;
          for (let k = 0; k < c; k++) acc[k]! += px[o + k]! * wgt;
          area += wgt;
        }
      }
      const o = (y * nw + x) * c;
      for (let k = 0; k < c; k++) out[o + k] = Math.round(acc[k]! / area);
    }
  }
  return out;
}

function resampleEffects(doc: PDFDocument, opts: OptimizeOptions, report: OptimizeReport) {
  const ctx = doc.context;
  const placed = imagePlacements(doc);
  const masks = new Set<string>();
  for (const [, obj] of ctx.enumerateIndirectObjects()) {
    const m = obj instanceof PDFRawStream ? obj.dict.get(PDFName.of('SMask')) : undefined;
    if (m instanceof PDFRef) masks.add(m.toString());
  }
  for (const [ref, obj] of ctx.enumerateIndirectObjects()) {
    if (!(obj instanceof PDFRawStream) || obj.dict.get(PDFName.of('Subtype')) !== PDFName.of('Image') || masks.has(ref.toString())) continue;
    const w = num(obj.dict, 'Width'), h = num(obj.dict, 'Height');
    const at = placed.get(ref.toString());
    if (!at || opts.knownSizes.has(`${w}x${h}`) || num(obj.dict, 'BitsPerComponent') !== 8) continue;
    const want = { w: Math.max(1, Math.round((at.w / 72) * opts.effectDpi)), h: Math.max(1, Math.round((at.h / 72) * opts.effectDpi)) };
    if (w <= want.w * (1 + opts.abovePct / 100) && h <= want.h * (1 + opts.abovePct / 100)) continue;
    const nw = Math.min(w, want.w), nh = Math.min(h, want.h);
    const c = channels(doc, obj.dict);
    if (!c) continue;
    const isJpeg = obj.dict.get(PDFName.of('Filter')) === PDFName.of('DCTDecode');
    let data: Uint8Array | null;
    if (isJpeg) data = c === 3 && opts.resizeJpeg ? opts.resizeJpeg(obj.contents, nw, nh) : null;
    else {
      const raw = obj.dict.get(PDFName.of('DecodeParms')) ? null : streamBytes(obj);
      data = raw && raw.length === w * h * c ? deflateSync(resample(raw, w, h, c, nw, nh), { level: 9 }) : null;
    }
    if (!data) continue;
    const mref = obj.dict.get(PDFName.of('SMask'));
    const mask = mref instanceof PDFRef ? ctx.lookup(mref) : undefined;
    if (mask instanceof PDFRawStream) {
      const mraw = mask.dict.get(PDFName.of('DecodeParms')) ? null : streamBytes(mask);
      const mw = num(mask.dict, 'Width'), mh = num(mask.dict, 'Height');
      if (!mraw || mraw.length !== mw * mh) continue;
      const md = mask.dict.clone(ctx);
      md.set(PDFName.of('Width'), PDFNumber.of(nw));
      md.set(PDFName.of('Height'), PDFNumber.of(nh));
      md.set(PDFName.of('Filter'), PDFName.of('FlateDecode'));
      const mbytes = deflateSync(resample(mraw, mw, mh, 1, nw, nh), { level: 9 });
      report.resampledBytes += mask.contents.length - mbytes.length;
      ctx.assign(mref as PDFRef, PDFRawStream.of(md, mbytes));
    }
    const d = obj.dict.clone(ctx);
    d.set(PDFName.of('Width'), PDFNumber.of(nw));
    d.set(PDFName.of('Height'), PDFNumber.of(nh));
    if (!isJpeg) d.set(PDFName.of('Filter'), PDFName.of('FlateDecode'));
    report.resampledRasters++;
    report.resampledBytes += obj.contents.length - data.length;
    ctx.assign(ref, PDFRawStream.of(d, data));
  }
}

/** Row filters tried: None, Up, Paeth (Sub and Average rarely win on these rasters and cost as much). */
const FILTERS = [0, 2, 4];

/** PNG row filters, the cheapest per row by sum of |bytes| — PDF Predictor 15. */
export function pngPredict(raw: Uint8Array, w: number, h: number, c: number): Uint8Array {
  const stride = w * c;
  const out = new Uint8Array((stride + 1) * h);
  const cand = Array.from({ length: 5 }, () => new Uint8Array(stride));
  const zero = new Uint8Array(stride);
  for (let y = 0; y < h; y++) {
    const row = raw.subarray(y * stride, (y + 1) * stride);
    const up = y ? raw.subarray((y - 1) * stride, y * stride) : zero;
    let best = 0, bestSum = Number.POSITIVE_INFINITY;
    for (const f of FILTERS) {
      const o = cand[f]!;
      let sum = 0;
      for (let i = 0; i < stride; i++) {
        const a = i >= c ? row[i - c]! : 0, b = up[i]!, cc = i >= c ? up[i - c]! : 0;
        let pred = 0;
        if (f === 1) pred = a;
        else if (f === 2) pred = b;
        else if (f === 3) pred = (a + b) >> 1;
        else if (f === 4) { const p = a + b - cc, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - cc); pred = pa <= pb && pa <= pc ? a : pb <= pc ? b : cc; }
        const v = (row[i]! - pred) & 255;
        o[i] = v;
        sum += v < 128 ? v : 256 - v;
      }
      if (sum < bestSum) { bestSum = sum; best = f; }
    }
    out[y * (stride + 1)] = best;
    out.set(cand[best]!, y * (stride + 1) + 1);
  }
  return out;
}

const deflateAsync = promisify(deflate);

/** Lossless images (and their masks) re-deflated with PNG predictors on the zlib thread pool; kept only when smaller. */
async function repackImages(doc: PDFDocument, report: OptimizeReport) {
  const jobs: Array<Promise<void>> = [];
  for (const [ref, obj] of doc.context.enumerateIndirectObjects()) {
    if (!(obj instanceof PDFRawStream) || obj.dict.get(PDFName.of('Subtype')) !== PDFName.of('Image')) continue;
    if (obj.dict.get(PDFName.of('Filter')) !== PDFName.of('FlateDecode') || obj.dict.get(PDFName.of('DecodeParms')) || num(obj.dict, 'BitsPerComponent') !== 8) continue;
    const w = num(obj.dict, 'Width'), h = num(obj.dict, 'Height');
    const c = obj.dict.get(PDFName.of('ColorSpace')) ? channels(doc, obj.dict) : 1; // an SMask has no colour space: one channel
    if (!c || obj.contents.length < 64 * 1024) continue; // small rasters: not worth the time
    const raw = streamBytes(obj);
    if (!raw || raw.length !== w * h * c) continue;
    jobs.push(deflateAsync(pngPredict(raw, w, h, c), { level: 6 }).then((z) => {
      if (z.length >= obj.contents.length) return;
      const d = obj.dict.clone(doc.context);
      d.set(PDFName.of('DecodeParms'), doc.context.obj({ Predictor: 15, Colors: c, BitsPerComponent: 8, Columns: w }));
      report.repackedBytes += obj.contents.length - z.length;
      doc.context.assign(ref, PDFRawStream.of(d, z));
    }));
  }
  await Promise.all(jobs);
}

/** Streams stored without a filter get Flate; Chromium's Flate content (page drawing, fonts) is redone at level 9. Kept only when smaller. */
function compressAll(doc: PDFDocument) {
  for (const [ref, obj] of doc.context.enumerateIndirectObjects()) {
    if (!(obj instanceof PDFRawStream) || obj.contents.length < 128 || obj.dict.get(PDFName.of('Subtype')) === PDFName.of('Image')) continue;
    const filter = obj.dict.get(PDFName.of('Filter'));
    if (filter && (filter !== PDFName.of('FlateDecode') || obj.dict.get(PDFName.of('DecodeParms')) || obj.contents.length < 8 * 1024)) continue;
    const raw = filter ? streamBytes(obj) : obj.contents;
    if (!raw) continue;
    const z = deflateSync(raw, { level: 9 });
    if (z.length >= obj.contents.length) continue;
    const d = obj.dict.clone(doc.context);
    d.set(PDFName.of('Filter'), PDFName.of('FlateDecode'));
    doc.context.assign(ref, PDFRawStream.of(d, z));
  }
}

function dropLinks(doc: PDFDocument) {
  for (const page of doc.getPages()) {
    const annots = page.node.Annots();
    if (!annots) continue;
    const keep = annots.asArray().filter((a) => {
      const d = a instanceof PDFRef ? doc.context.lookup(a) : a;
      return !(d instanceof PDFDict && d.get(PDFName.of('Subtype')) === PDFName.of('Link'));
    });
    if (keep.length) page.node.set(PDFName.of('Annots'), doc.context.obj(keep));
    else page.node.delete(PDFName.of('Annots'));
  }
}
