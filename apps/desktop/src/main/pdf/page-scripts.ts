/*
 * Scripts run inside the hidden print window (blueprint RENDERING/05). Plain JS strings on purpose: a
 * bundled function's toString() can pick up helpers (e.g. esbuild's __name) that do not exist there.
 * The page keeps its state on window.__archa. Every decision (crop, size, format) is made in main by
 * the tested pure functions in @archa/protocol; the page only measures, decodes and encodes.
 */

/** Waits for fonts and images, then lists every place an image is shown: box, fit, visible part, natural size. */
export const MEASURE = String.raw`(async () => {
  await document.fonts.ready;
  await Promise.all([...document.images].map((im) => im.decode().catch(() => null)));
  const A = (window.__archa = { els: [], images: new Map() });
  const load = (url) => {
    if (!A.images.has(url)) A.images.set(url, new Promise((res) => { const im = new Image(); im.onload = () => res(im); im.onerror = () => res(null); im.src = url; }));
    return A.images.get(url);
  };
  const split = (v) => { const out = []; let depth = 0, cur = ''; for (const ch of v) { if (ch === '(') depth++; if (ch === ')') depth--; if (ch === ',' && !depth) { out.push(cur.trim()); cur = ''; } else cur += ch; } if (cur.trim()) out.push(cur.trim()); return out; };
  const frac = (v) => { const m = /^(-?[\d.]+)%$/.exec(v || ''); return m ? Number(m[1]) / 100 : 0.5; };
  const anchor = (pos) => { const [x, y] = (pos || '50% 50%').split(/\s+/); return { x: frac(x), y: frac(y ?? x) }; };
  const rectOf = (r) => ({ x: r.left, y: r.top, w: r.width, h: r.height });
  const cut = (a, b) => { const x = Math.max(a.x, b.x), y = Math.max(a.y, b.y); return { x, y, w: Math.max(0, Math.min(a.x + a.w, b.x + b.w) - x), h: Math.max(0, Math.min(a.y + a.h, b.y + b.h) - y) }; };
  // Visible part in box-local px: the box cut by every clipping ancestor and the page. Unknown under rotation.
  const visible = (el, root) => {
    const r = el.getBoundingClientRect();
    if (Math.abs(r.width - el.offsetWidth) > 1 || Math.abs(r.height - el.offsetHeight) > 1) return undefined;
    let v = rectOf(r);
    for (let a = el.parentElement; a && a !== document.body; a = a.parentElement) {
      if (getComputedStyle(a).overflow !== 'visible' || a === root) v = cut(v, rectOf(a.getBoundingClientRect()));
      if (a === root) break;
    }
    return { x: v.x - r.left, y: v.y - r.top, w: v.w, h: v.h };
  };
  // The image is all the element paints, so a mask on it masks nothing else (transparent photos as JPEG + mask).
  const plain = (el, cs) => !el.children.length && !el.textContent.trim() && cs.boxShadow === 'none' && cs.filter === 'none' && /^(transparent|rgba\(0, 0, 0, 0\))$/.test(cs.backgroundColor) && !parseFloat(cs.borderTopWidth) && !parseFloat(cs.borderLeftWidth);
  const usages = [];
  const pages = [...document.querySelectorAll('[data-archa-page]')];
  for (const [page, holder] of pages.entries()) {
    holder.style.display = 'block';
    const root = holder.firstElementChild;
    for (const el of holder.querySelectorAll('*')) {
      const cs = getComputedStyle(el);
      if (el.tagName === 'IMG' && el.currentSrc) {
        const fit = cs.objectFit === 'contain' ? 'contain' : cs.objectFit === 'fill' ? 'fill' : cs.objectFit === 'cover' ? 'cover' : null;
        if (!fit || !el.naturalWidth) continue;
        A.els.push({ el, layer: -1 });
        usages.push({ uid: A.els.length - 1, page, url: el.currentSrc, fit, box: { w: el.offsetWidth, h: el.offsetHeight }, anchor: anchor(cs.objectPosition), natural: { w: el.naturalWidth, h: el.naturalHeight }, visible: visible(el, root), solo: plain(el, cs) });
        continue;
      }
      if (!cs.backgroundImage.includes('url(')) continue;
      const imgs = split(cs.backgroundImage), sizes = split(cs.backgroundSize), poss = split(cs.backgroundPosition), reps = split(cs.backgroundRepeat);
      for (const [layer, img] of imgs.entries()) {
        const m = /^url\("?(.*?)"?\)$/.exec(img);
        if (!m) continue;
        const size = sizes[layer % sizes.length], rep = reps[layer % reps.length];
        const fit = size === 'cover' ? 'cover' : size === 'contain' ? 'contain' : size === '100% 100%' ? 'fill' : null;
        if (!fit || rep !== 'no-repeat') continue;
        const im = await load(m[1]);
        if (!im || !im.naturalWidth) continue;
        A.els.push({ el, layer });
        usages.push({ uid: A.els.length - 1, page, url: im.currentSrc || m[1], fit, box: { w: el.offsetWidth, h: el.offsetHeight }, anchor: anchor(poss[layer % poss.length]), natural: { w: im.naturalWidth, h: im.naturalHeight }, visible: visible(el, root), solo: imgs.length === 1 && plain(el, cs) });
      }
    }
    holder.style.display = '';
  }
  return usages;
})()`;

/** Per source: transparency in use, and how many distinct colours a small sample has (flat graphic vs photo). */
export const ANALYZE = `(async (urls) => {
  const A = window.__archa, out = {};
  for (const url of urls) {
    const im = await new Promise((res) => { const i = new Image(); i.onload = () => res(i); i.onerror = () => res(null); i.src = url; });
    if (!im) continue;
    A.images.set(url, Promise.resolve(im));
    const w = Math.min(128, im.naturalWidth), h = Math.min(128, im.naturalHeight);
    const c = new OffscreenCanvas(w, h), g = c.getContext('2d', { willReadFrequently: true });
    g.drawImage(im, 0, 0, w, h);
    const d = g.getImageData(0, 0, w, h).data;
    let alpha = false; const seen = new Set();
    for (let i = 0; i < d.length; i += 4) { if (d[i + 3] < 250) alpha = true; seen.add((d[i] << 16) | (d[i + 1] << 8) | d[i + 2]); }
    out[url] = { hasAlpha: alpha, colorRatio: seen.size / (w * h) };
  }
  return out;
})`;

/** Crops, resamples (halving steps, then a high-quality last pass) and encodes; returns { format, parts: [bytes] or [jpeg, mask] }. */
export const ENCODE = `(async (jobs) => {
  const A = window.__archa;
  const one = async (j) => {
    const im = await A.images.get(j.url) ?? await new Promise((res) => { const i = new Image(); i.onload = () => res(i); i.onerror = () => res(null); i.src = j.url; });
    if (!im) return null;
    let src = im, sx = j.crop.x, sy = j.crop.y, sw = j.crop.w, sh = j.crop.h;
    while (sw / 2 >= j.out.w && sh / 2 >= j.out.h) {
      const c = new OffscreenCanvas(Math.ceil(sw / 2), Math.ceil(sh / 2)), g = c.getContext('2d');
      g.imageSmoothingQuality = 'high';
      g.drawImage(src, sx, sy, sw, sh, 0, 0, c.width, c.height);
      src = c; sx = 0; sy = 0; sw = c.width; sh = c.height;
    }
    const masked = j.format === 'jpeg-masked';
    const c = new OffscreenCanvas(j.out.w, j.out.h), g = c.getContext('2d', { willReadFrequently: j.gray || masked });
    if (j.format === 'jpeg') { g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height); }
    g.imageSmoothingQuality = 'high';
    g.drawImage(src, sx, sy, sw, sh, 0, 0, c.width, c.height);
    if (j.gray || masked) {
      const px = g.getImageData(0, 0, c.width, c.height), d = px.data;
      if (j.gray) for (let i = 0; i < d.length; i += 4) { const l = Math.round(0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2]); d[i] = d[i + 1] = d[i + 2] = l; }
      if (masked) {
        // Mask: black with the picture's alpha. Colour: opaque; hidden pixels take the average colour so edges do not ring.
        const m = new ImageData(new Uint8ClampedArray(d), c.width, c.height);
        for (let i = 0; i < m.data.length; i += 4) m.data[i] = m.data[i + 1] = m.data[i + 2] = 0;
        let r = 0, gg = 0, b = 0, n = 0;
        for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 128) { r += d[i]; gg += d[i + 1]; b += d[i + 2]; n++; }
        const avg = n ? [r / n, gg / n, b / n] : [255, 255, 255];
        for (let i = 0; i < d.length; i += 4) { if (d[i + 3] < 8) { d[i] = avg[0]; d[i + 1] = avg[1]; d[i + 2] = avg[2]; } d[i + 3] = 255; }
        const mc = new OffscreenCanvas(c.width, c.height);
        mc.getContext('2d').putImageData(m, 0, 0);
        g.putImageData(px, 0, 0);
        const [color, mask] = await Promise.all([c.convertToBlob({ type: 'image/jpeg', quality: j.quality / 100 }), mc.convertToBlob({ type: 'image/png' })]);
        return { format: j.format, parts: [new Uint8Array(await color.arrayBuffer()), new Uint8Array(await mask.arrayBuffer())] };
      }
      g.putImageData(px, 0, 0);
    }
    const blob = await c.convertToBlob(j.format === 'jpeg' ? { type: 'image/jpeg', quality: j.quality / 100 } : { type: 'image/png' });
    // A flat graphic that turns out busy (a map): JPEG when the PNG is more than pngLimit × its size.
    if (j.format === 'png' && j.pngLimit) {
      const alt = await c.convertToBlob({ type: 'image/jpeg', quality: j.quality / 100 });
      if (blob.size > alt.size * j.pngLimit) return { format: 'jpeg', parts: [new Uint8Array(await alt.arrayBuffer())] };
    }
    return { format: j.format, parts: [new Uint8Array(await blob.arrayBuffer())] };
  };
  const out = new Array(jobs.length);
  let next = 0;
  await Promise.all([0, 1, 2, 3].map(async () => { while (next < jobs.length) { const i = next++; out[i] = await one(jobs[i]); } }));
  return out;
})`;

/** Points each usage at its encoded file, drawn exactly over the part that was visible. */
export const SWAP = `(async (items) => {
  const A = window.__archa;
  const split = (v) => { const out = []; let depth = 0, cur = ''; for (const ch of v) { if (ch === '(') depth++; if (ch === ')') depth--; if (ch === ',' && !depth) { out.push(cur.trim()); cur = ''; } else cur += ch; } if (cur.trim()) out.push(cur.trim()); return out; };
  await Promise.all([...new Set(items.flatMap((i) => (i.mask ? [i.url, i.mask] : [i.url])))].map((u) => { const im = new Image(); im.src = u; return im.decode().catch(() => null); }));
  const byEl = new Map();
  for (const it of items) {
    const { el, layer } = A.els[it.uid];
    let target = el;
    if (layer < 0) {
      // An <img> becomes a <div> with the same class and inline style, so its box and corners stay.
      if (!el.isConnected) continue;
      target = document.createElement('div');
      target.className = el.className;
      target.style.cssText = el.style.cssText;
      el.replaceWith(target);
    }
    if (!byEl.has(target)) {
      const cs = getComputedStyle(target);
      const imgs = layer < 0 ? [] : split(cs.backgroundImage);
      const n = imgs.length;
      const cyc = (v) => { const l = split(v); return Array.from({ length: n }, (_, i) => l[i % l.length]); };
      byEl.set(target, { imgs, sizes: cyc(cs.backgroundSize), poss: cyc(cs.backgroundPosition), reps: cyc(cs.backgroundRepeat) });
    }
    const s = byEl.get(target), L = layer < 0 ? s.imgs.length : layer;
    s.imgs[L] = 'url("' + it.url + '")';
    s.sizes[L] = it.dest.w + 'px ' + it.dest.h + 'px';
    s.poss[L] = it.dest.x + 'px ' + it.dest.y + 'px';
    s.reps[L] = 'no-repeat';
    if (it.mask) {
      for (const k of ['mask', 'webkitMask']) {
        target.style[k + 'Image'] = 'url("' + it.mask + '")';
        target.style[k + 'Size'] = s.sizes[L];
        target.style[k + 'Position'] = s.poss[L];
        target.style[k + 'Repeat'] = 'no-repeat';
      }
    }
  }
  for (const [el, s] of byEl) {
    el.style.backgroundImage = s.imgs.join(', ');
    el.style.backgroundSize = s.sizes.join(', ');
    el.style.backgroundPosition = s.poss.join(', ');
    el.style.backgroundRepeat = s.reps.join(', ');
  }
  return byEl.size;
})`;

/** Shows only page `i` at its own paper size, ready for printToPDF. */
export const showPage = (i: number, width: number, height: number) => `(() => {
  let st = document.getElementById('archa-print');
  if (!st) { st = document.createElement('style'); st.id = 'archa-print'; document.head.appendChild(st); }
  st.textContent = '@page { size: ${width}px ${height}px; margin: 0; } html, body { width: ${width}px; height: ${height}px; overflow: hidden; } [data-archa-page] { display: none; } [data-archa-page="${i}"] { display: block; }';
  return true;
})()`;
