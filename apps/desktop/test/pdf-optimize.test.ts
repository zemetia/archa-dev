import { deflateSync, inflateSync } from 'node:zlib';
import { describe, expect, it } from 'vitest';
import { PDFDocument, PDFName, type PDFNumber, PDFRawStream, PDFString, type PDFRef } from 'pdf-lib';
import { imagePlacements } from '../src/main/pdf/content';
import { grayCss } from '../src/main/pdf/gray';
import { optimizePdf, pngPredict, resample } from '../src/main/pdf/optimize';

/* PDF post-pass (blueprint RENDERING/05): dedup, effect rasters, PNG predictors, links, metadata. */

/** A one-page PDF drawing a w×h RGB Flate image at `pt` points wide. Same seed → same bytes, like Chromium. */
async function pageWithImage(w: number, h: number, pt: number, seed = 1, link = false): Promise<Uint8Array> {
  const doc = await PDFDocument.create({ updateMetadata: false });
  const px = new Uint8Array(w * h * 3).map((_, i) => (i * seed * 7 + (i >> 5)) & 255);
  const dict = doc.context.obj({ Type: 'XObject', Subtype: 'Image', Width: w, Height: h, ColorSpace: 'DeviceRGB', BitsPerComponent: 8, Filter: 'FlateDecode' });
  const ref = doc.context.register(PDFRawStream.of(dict, deflateSync(px)));
  const page = doc.addPage([pt, pt]);
  page.node.setXObject(PDFName.of('Im1'), ref);
  page.pushOperators(); // ensures a content stream exists
  const content = doc.context.register(PDFRawStream.of(doc.context.obj({}), new TextEncoder().encode(`q ${pt} 0 0 ${(pt * h) / w} 0 0 cm /Im1 Do Q`)));
  page.node.set(PDFName.of('Contents'), content);
  if (link) page.node.set(PDFName.of('Annots'), doc.context.obj([doc.context.obj({ Type: 'Annot', Subtype: 'Link', Rect: [0, 0, 10, 10], A: { S: 'URI', URI: PDFString.of('https://example.com') } })]));
  doc.setTitle('secret title');
  return doc.save({ useObjectStreams: false });
}

const images = async (bytes: Uint8Array) => {
  const doc = await PDFDocument.load(bytes);
  return doc.context.enumerateIndirectObjects().filter(([, o]) => o instanceof PDFRawStream && o.dict.get(PDFName.of('Subtype')) === PDFName.of('Image')).map(([ref, o]) => ({ ref: ref as PDFRef, s: o as PDFRawStream }));
};
const dim = (s: PDFRawStream, k: string) => (s.dict.get(PDFName.of(k)) as PDFNumber).asNumber();
const base = { stripMetadata: true, links: true, effectDpi: 150, abovePct: 20, knownSizes: new Set<string>() };

describe('optimizePdf', () => {
  it('embeds an image used on several pages once', async () => {
    const page = await pageWithImage(40, 40, 400);
    const known = { ...base, knownSizes: new Set(['40x40']) };
    const { bytes, report } = await optimizePdf([page, page, page], known);
    const doc = await PDFDocument.load(bytes);
    expect(doc.getPageCount()).toBe(3);
    expect(await images(bytes)).toHaveLength(1);
    expect(report.dedupedStreams).toBeGreaterThanOrEqual(2);
  });

  it('keeps different images apart', async () => {
    const { bytes } = await optimizePdf([await pageWithImage(40, 40, 400, 1), await pageWithImage(40, 40, 400, 3)], { ...base, knownSizes: new Set(['40x40']) });
    expect(await images(bytes)).toHaveLength(2);
  });

  it('resamples an effect raster sharper than the effect dpi, but not rasters we encoded', async () => {
    // 600 px over 72 pt = 600 dpi; effects at 150 dpi want 150 px.
    const page = await pageWithImage(600, 600, 72);
    const { bytes, report } = await optimizePdf([page], base);
    const [img] = await images(bytes);
    expect(dim(img!.s, 'Width')).toBe(150);
    expect(inflateSync(img!.s.contents)).toHaveLength(150 * 150 * 3); // small: no predictor repack
    expect(report.resampledRasters).toBe(1);
    const kept = await optimizePdf([page], { ...base, knownSizes: new Set(['600x600']) });
    expect(dim((await images(kept.bytes))[0]!.s, 'Width')).toBe(600);
  });

  it('drops links and metadata when asked, keeps them otherwise', async () => {
    const page = await pageWithImage(8, 8, 100, 1, true);
    const stripped = await PDFDocument.load((await optimizePdf([page], { ...base, links: false })).bytes);
    expect(stripped.getPage(0).node.Annots()).toBeUndefined();
    expect(stripped.getTitle()).toBeUndefined();
    const kept = await PDFDocument.load((await optimizePdf([page], { ...base, stripMetadata: false, title: 'Deck' })).bytes);
    expect(kept.getPage(0).node.Annots()?.size()).toBe(1);
    expect(kept.getTitle()).toBe('Deck');
    expect(kept.getCreator()).toBe('ArchaDev');
  });

  it('finds where images are drawn, through cm', async () => {
    const doc = await PDFDocument.load(await pageWithImage(100, 50, 300));
    expect([...imagePlacements(doc).values()]).toEqual([{ w: 300, h: 150 }]);
  });
});

describe('pixels', () => {
  it('area-average resample keeps flat colour and averages pairs', () => {
    expect([...resample(new Uint8Array([10, 10, 10, 10]), 2, 2, 1, 1, 1)]).toEqual([10]);
    expect([...resample(new Uint8Array([0, 200, 100, 100]), 4, 1, 1, 2, 1)]).toEqual([100, 100]);
  });

  it('PNG predictor output decodes back to the same pixels', () => {
    const w = 7, h = 5, c = 3;
    const raw = new Uint8Array(w * h * c).map((_, i) => (i * 37 + (i % 11) * 5) & 255);
    const enc = pngPredict(raw, w, h, c);
    // Reverse the filters as a PDF reader does.
    const out = new Uint8Array(w * h * c), stride = w * c;
    for (let y = 0; y < h; y++) {
      const f = enc[y * (stride + 1)]!;
      for (let i = 0; i < stride; i++) {
        const a = i >= c ? out[y * stride + i - c]! : 0, b = y ? out[(y - 1) * stride + i]! : 0, cc = i >= c && y ? out[(y - 1) * stride + i - c]! : 0;
        const p = a + b - cc, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - cc);
        const pred = f === 1 ? a : f === 2 ? b : f === 3 ? (a + b) >> 1 : f === 4 ? (pa <= pb && pa <= pc ? a : pb <= pc ? b : cc) : 0;
        out[y * stride + i] = (enc[y * (stride + 1) + 1 + i]! + pred) & 255;
      }
    }
    expect([...out]).toEqual([...raw]);
  });

  it('grayscale CSS turns colours into their luminance, keeping alpha', () => {
    expect(grayCss('color: #ff0000; fill: #00ff0080; x: rgba(0, 0, 255, 0.5)')).toBe('color: #363636; fill: #b6b6b680; x: rgba(18, 18, 18, 0.5)');
  });
});
