import { inflateSync } from 'node:zlib';
import { PDFArray, PDFDict, PDFName, PDFNumber, PDFRawStream, PDFRef, type PDFDocument, type PDFObject } from 'pdf-lib';

/*
 * Where each image XObject is drawn (blueprint RENDERING/05): a small content-stream interpreter that
 * follows q / Q / cm and Do (into form XObjects too) and records the largest size, in PDF points, at
 * which every image appears. The optimizer uses it to find rasters sharper than they need to be.
 */

type M = [number, number, number, number, number, number];
const mul = (a: M, b: M): M => [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3], a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5]];
const ID: M = [1, 0, 0, 1, 0, 0];

/** Decoded bytes of a stream (Flate or none); null for filters we do not read. */
export function streamBytes(s: PDFRawStream): Uint8Array | null {
  const f = s.dict.get(PDFName.of('Filter'));
  const name = f instanceof PDFArray ? (f.size() === 1 ? f.get(0) : null) : f;
  if (!name) return s.contents;
  return name === PDFName.of('FlateDecode') ? inflateSync(s.contents) : null;
}

/** Operands + operator, in order. Strings, arrays and dicts are skipped as single operands. */
export function* tokens(src: Uint8Array): Generator<{ op: string; args: Array<number | string> }> {
  const s = Buffer.from(src).toString('latin1');
  let args: Array<number | string> = [];
  let i = 0;
  const ws = (c: string) => c === ' ' || c === '\n' || c === '\r' || c === '\t' || c === '\f' || c === '\0';
  const delim = (c: string) => '()<>[]{}/%'.includes(c);
  while (i < s.length) {
    const c = s[i]!;
    if (ws(c)) { i++; continue; }
    if (c === '%') { while (i < s.length && s[i] !== '\n' && s[i] !== '\r') i++; continue; }
    if (c === '(') { let depth = 0; for (; i < s.length; i++) { if (s[i] === '\\') { i++; continue; } if (s[i] === '(') depth++; else if (s[i] === ')' && --depth === 0) { i++; break; } } args.push(''); continue; }
    if (c === '<' && s[i + 1] === '<') { let depth = 0; for (; i < s.length; i++) { if (s.startsWith('<<', i)) { depth++; i++; } else if (s.startsWith('>>', i)) { depth--; i++; if (!depth) { i++; break; } } } args.push(''); continue; }
    if (c === '<') { i = s.indexOf('>', i) + 1 || s.length; args.push(''); continue; }
    if (c === '[' || c === ']' || c === '{' || c === '}') { i++; continue; }
    if (c === '/') { let j = i + 1; while (j < s.length && !ws(s[j]!) && !delim(s[j]!)) j++; args.push(s.slice(i + 1, j)); i = j; continue; }
    let j = i;
    while (j < s.length && !ws(s[j]!) && !delim(s[j]!)) j++;
    const word = s.slice(i, j);
    i = j === i ? i + 1 : j;
    if (!word) continue;
    const n = Number(word);
    if (!Number.isNaN(n)) { args.push(n); continue; }
    if (word === 'ID') { const end = s.indexOf('EI', i); i = end < 0 ? s.length : end + 2; args = []; continue; } // inline image data
    yield { op: word, args };
    args = [];
  }
}

/** Largest drawn size (points) per image object, keyed by `ref.toString()`. */
export function imagePlacements(doc: PDFDocument): Map<string, { w: number; h: number }> {
  const out = new Map<string, { w: number; h: number }>();
  const ctx = doc.context;
  const lookupDict = (o: PDFObject | undefined): PDFDict | undefined => {
    const v = o instanceof PDFRef ? ctx.lookup(o) : o;
    return v instanceof PDFDict ? v : v instanceof PDFRawStream ? v.dict : undefined;
  };
  const run = (data: Uint8Array, resources: PDFDict | undefined, base: M, depth: number) => {
    const xobjects = lookupDict(resources?.get(PDFName.of('XObject')));
    const stack: M[] = [];
    let ctm = base;
    for (const { op, args } of tokens(data)) {
      if (op === 'q') stack.push(ctm);
      else if (op === 'Q') ctm = stack.pop() ?? base;
      else if (op === 'cm' && args.length >= 6) ctm = mul(args.slice(-6) as M, ctm);
      else if (op === 'Do' && typeof args[0] === 'string' && xobjects) {
        const ref = xobjects.get(PDFName.of(args[0]));
        const obj = ref instanceof PDFRef ? ctx.lookup(ref) : undefined;
        if (!(obj instanceof PDFRawStream) || !(ref instanceof PDFRef)) continue;
        const sub = obj.dict.get(PDFName.of('Subtype'));
        if (sub === PDFName.of('Image')) {
          const w = Math.hypot(ctm[0], ctm[1]), h = Math.hypot(ctm[2], ctm[3]);
          const prev = out.get(ref.toString());
          out.set(ref.toString(), { w: Math.max(w, prev?.w ?? 0), h: Math.max(h, prev?.h ?? 0) });
        } else if (sub === PDFName.of('Form') && depth < 12) {
          const m = obj.dict.get(PDFName.of('Matrix'));
          const fm = m instanceof PDFArray ? (m.asArray().map((x) => (x instanceof PDFNumber ? x.asNumber() : 0)) as M) : ID;
          const bytes = streamBytes(obj);
          if (bytes) run(bytes, lookupDict(obj.dict.get(PDFName.of('Resources'))) ?? resources, mul(fm, ctm), depth + 1);
        }
      }
    }
  };
  for (const page of doc.getPages()) {
    const contents = page.node.Contents();
    const parts = contents instanceof PDFArray ? contents.asArray() : contents ? [contents] : [];
    const chunks: Uint8Array[] = [];
    for (const p of parts) {
      const s = p instanceof PDFRef ? ctx.lookup(p) : p;
      const b = s instanceof PDFRawStream ? streamBytes(s) : null;
      if (b) chunks.push(b, new Uint8Array([10]));
    }
    run(Buffer.concat(chunks), page.node.Resources(), ID, 0);
  }
  return out;
}
