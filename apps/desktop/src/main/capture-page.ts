/*
 * In-page side of `capture` (blueprint BROWSER/05): runs in a hidden capture window after the page settled.
 * Returns plain JSON: sections, exact copy, design tokens, asset URLs, stylesheet URLs and a layout tree of
 * every visible box (the input of `importCapture`). Plain JS in a string: no backticks or `${` inside.
 */

/** Scrolls the page top to bottom so lazy images and reveal-on-scroll content load, then back to the top. */
export const SCROLL_THROUGH = String.raw`(async () => {
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const H = () => Math.max(document.documentElement.scrollHeight, document.body ? document.body.scrollHeight : 0);
  const step = Math.max(200, Math.round(window.innerHeight * 0.8));
  for (let y = 0, i = 0; y < H() && i < 80; y += step, i++) { window.scrollTo(0, y); await sleep(70); }
  window.scrollTo(0, H()); await sleep(150);
  window.scrollTo(0, 0); await sleep(120);
  document.querySelectorAll('img[loading="lazy"]').forEach((img) => { img.loading = 'eager'; });
  await Promise.race([Promise.all([...document.images].filter((i) => !i.complete).map((i) => new Promise((r) => { i.onload = i.onerror = r; }))), sleep(4000)]);
  if (document.fonts && document.fonts.ready) await Promise.race([document.fonts.ready, sleep(3000)]);
  return H();
})()`;

/** Freezes motion so screenshots and boxes match: no animations, transitions or smooth scrolling. */
export const FREEZE_CSS = '*,*::before,*::after{animation-duration:0s!important;animation-delay:0s!important;transition:none!important;scroll-behavior:auto!important;caret-color:transparent!important}';

export const CAPTURE_PAGE = String.raw`(() => {
  const VW = window.innerWidth;
  const clean = (s) => String(s || '').replace(/\s+/g, ' ').trim();
  const sy = window.scrollY, sx = window.scrollX;
  const rectOf = (r) => ({ x: Math.round(r.left + sx), y: Math.round(r.top + sy), w: Math.round(r.width), h: Math.round(r.height) });
  const visible = (el, cs) => cs.display !== 'none' && cs.visibility !== 'hidden' && cs.visibility !== 'collapse' && Number(cs.opacity) > 0.01;

  /* ------------------------------ colours ------------------------------ */
  // Any CSS colour (oklch, color(), named…) → #rrggbb[aa], by painting one pixel; cached per string.
  const cvs = document.createElement('canvas'); cvs.width = cvs.height = 1;
  const cv = cvs.getContext('2d', { willReadFrequently: true });
  const hexCache = new Map();
  const h2 = (v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0');
  const toHex = (c) => {
    if (!c || c === 'transparent' || c === 'rgba(0, 0, 0, 0)' || c === 'none') return null;
    if (hexCache.has(c)) return hexCache.get(c);
    let out = null;
    const m = /^rgba?\(([\d.]+),\s*([\d.]+),\s*([\d.]+)(?:,\s*([\d.]+))?\)$/.exec(c);
    if (m) { const a = m[4] === undefined ? 1 : +m[4]; out = a <= 0.01 ? null : '#' + h2(+m[1]) + h2(+m[2]) + h2(+m[3]) + (a < 0.995 ? h2(a * 255) : ''); }
    else {
      try {
        cv.clearRect(0, 0, 1, 1); cv.fillStyle = '#000'; cv.fillStyle = c; cv.fillRect(0, 0, 1, 1);
        const d = cv.getImageData(0, 0, 1, 1).data;
        // Canvas stores premultiplied-then-unpremultiplied bytes: good to a step for translucent colours.
        out = d[3] <= 2 ? null : '#' + h2(d[0]) + h2(d[1]) + h2(d[2]) + (d[3] < 253 ? h2(d[3]) : '');
      } catch (e) { out = null; }
    }
    hexCache.set(c, out);
    return out;
  };
  const colorTally = new Map();
  const tallyColor = (hex, kind, weight) => { if (!hex) return; const k = kind + ' ' + hex; colorTally.set(k, (colorTally.get(k) || 0) + weight); };

  /* ------------------------------ paints ------------------------------ */
  const urlsIn = (s) => { const out = []; const re = /url\(\s*(['"]?)([^'")]+)\1\s*\)/g; let m; while ((m = re.exec(s))) out.push(new URL(m[2], document.baseURI).href); return out; };
  const splitTop = (s) => { const out = []; let depth = 0, cur = ''; for (const ch of s) { if (ch === '(') depth++; if (ch === ')') depth--; if (ch === ',' && depth === 0) { out.push(cur); cur = ''; } else cur += ch; } if (cur.trim()) out.push(cur); return out.map((x) => x.trim()); };
  const gradient = (g) => {
    const m = /^(repeating-)?(linear|radial)-gradient\((.*)\)$/.exec(g);
    if (!m || m[1]) return null;
    const parts = splitTop(m[3]);
    let angle = 180;
    if (m[2] === 'linear') {
      const first = parts[0];
      const deg = /^(-?[\d.]+)deg$/.exec(first);
      const to = /^to (.+)$/.exec(first);
      if (deg) { angle = +deg[1]; parts.shift(); }
      else if (to) { const d = { top: 0, right: 90, bottom: 180, left: 270, 'top right': 45, 'right top': 45, 'bottom right': 135, 'right bottom': 135, 'bottom left': 225, 'left bottom': 225, 'top left': 315, 'left top': 315 }; angle = d[to[1]] !== undefined ? d[to[1]] : 180; parts.shift(); }
    } else if (!/^(rgb|#|hsl|[a-z]+\s*$)/.test(parts[0]) || / at |circle|ellipse/.test(parts[0])) parts.shift();
    const stops = [];
    parts.forEach((p, i) => {
      const cm = /^((?:rgba?|hsla?)\([^)]*\)|#[0-9a-f]+|[a-z]+)\s*([\d.]+%)?/i.exec(p);
      if (!cm) return;
      const color = toHex(cm[1]) || '#00000000';
      stops.push({ color, position: cm[2] ? parseFloat(cm[2]) / 100 : parts.length > 1 ? i / (parts.length - 1) : 0 });
    });
    return stops.length >= 2 ? { type: m[2] === 'linear' ? 'linear-gradient' : 'radial-gradient', angle, stops } : null;
  };
  const shadows = (s, inset) => {
    if (!s || s === 'none') return [];
    return splitTop(s).map((p) => {
      const isInset = /\binset\b/.test(p);
      if (inset !== undefined && isInset !== inset) return null;
      const cm = /(rgba?\([^)]*\)|#[0-9a-f]+)/i.exec(p);
      const nums = p.replace(/(rgba?\([^)]*\)|#[0-9a-f]+|inset)/gi, '').trim().split(/\s+/).map(parseFloat).filter((n) => !isNaN(n));
      const color = toHex(cm ? cm[1] : '#000');
      if (!color) return null;
      return { type: isInset ? 'inner-shadow' : 'drop-shadow', x: nums[0] || 0, y: nums[1] || 0, blur: nums[2] || 0, color };
    }).filter(Boolean);
  };

  /* ------------------------------ assets ------------------------------ */
  const assets = new Map();
  const asset = (url, kind) => { if (!url || url.startsWith('data:') && url.length > 200000) return url; if (!assets.has(url)) assets.set(url, kind); return url; };

  /* ------------------------------ text ------------------------------ */
  const INLINE = new Set(['inline', 'inline-block', 'contents']);
  const lineHeight = (cs) => { const fs = parseFloat(cs.fontSize) || 16; return cs.lineHeight === 'normal' ? 1.2 : Math.round((parseFloat(cs.lineHeight) / fs) * 100) / 100; };
  const firstFamily = (f) => clean(String(f || '').split(',')[0]).replace(/^['"]|['"]$/g, '');
  const textCase = (t) => (t === 'uppercase' ? 'upper' : t === 'lowercase' ? 'lower' : t === 'capitalize' ? 'title' : 'none');
  const fontTally = new Map(), sizeTally = new Map();
  /** An element whose content is only text and inline elements (no block or replaced children): one text box. */
  const isTextBlock = (el) => {
    let hasText = false;
    for (const c of el.childNodes) {
      if (c.nodeType === 3) { if (c.textContent.trim()) hasText = true; continue; }
      if (c.nodeType !== 1) continue;
      const tag = c.tagName;
      if (tag === 'BR' || tag === 'WBR') continue;
      if (/^(IMG|SVG|VIDEO|CANVAS|PICTURE|IFRAME|INPUT|SELECT|TEXTAREA|svg)$/.test(tag)) return false;
      const cs = getComputedStyle(c);
      if (!visible(c, cs)) continue;
      if (!INLINE.has(cs.display)) return false;
      if (cs.display === 'inline-block' && (toHex(cs.backgroundColor) || parseFloat(cs.borderTopWidth) > 0)) return false;
      if (!isTextBlock(c) && c.textContent.trim()) return false;
      if (c.textContent.trim()) hasText = true;
    }
    return hasText;
  };
  const textNode = (el, cs) => {
    const range = document.createRange();
    range.selectNodeContents(el);
    const r = range.getBoundingClientRect();
    if (r.width < 1 || r.height < 1) return null;
    const fs = parseFloat(cs.fontSize) || 16;
    const lhPx = lineHeight(cs) * fs;
    // The text as the browser laid it out: whitespace collapsed like CSS, a line break wherever the browser
    // started a new line (so the canvas keeps the same lines even when its font measures a little wider).
    // Each character remembers the element it came from, for spans.
    let out = '';
    const owners = [];
    let lastTop = null;
    const pre = /^pre/.test(cs.whiteSpace);
    const push = (ch, owner) => { out += ch; owners.push(owner); };
    const walk = (node) => {
      for (const c of node.childNodes) {
        if (c.nodeType === 1) {
          if (c.tagName === 'BR') { if (out && !out.endsWith('\n')) { if (out.endsWith(' ')) { out = out.slice(0, -1) + '\n'; } else push('\n', c.parentElement); } lastTop = null; continue; }
          const ccs = getComputedStyle(c);
          if (!visible(c, ccs)) continue;
          walk(c);
          continue;
        }
        if (c.nodeType !== 3) continue;
        const s = String(c.textContent || '');
        for (let j = 0; j < s.length; j++) {
          let ch = s[j];
          const ws = /\s/.test(ch);
          if (ws && !pre) { if (!out || out.endsWith(' ') || out.endsWith('\n')) continue; ch = ' '; }
          if (!ws) {
            range.setStart(c, j); range.setEnd(c, j + 1);
            const rr = range.getClientRects()[0];
            if (rr) {
              if (lastTop !== null && rr.top > lastTop + lhPx * 0.5 && out && !out.endsWith('\n')) {
                if (out.endsWith(' ')) out = out.slice(0, -1) + '\n'; else push('\n', c.parentElement);
              }
              lastTop = rr.top;
            }
          }
          push(ch, c.parentElement);
        }
      }
    };
    walk(el);
    const lead = out.length - out.trimStart().length;
    const text = out.trim();
    if (!text) return null;
    const own = owners.slice(lead, lead + text.length);
    const family = firstFamily(cs.fontFamily);
    fontTally.set(family + ' ' + cs.fontWeight, (fontTally.get(family + ' ' + cs.fontWeight) || 0) + text.length);
    sizeTally.set(fs, (sizeTally.get(fs) || 0) + text.length);
    const color = toHex(cs.color);
    tallyColor(color, 'text', text.length);
    // Inline children with their own colour / weight / style become spans of the text.
    const styleCache = new Map();
    const diff = (owner) => {
      if (!owner || owner === el) return '';
      if (styleCache.has(owner)) return styleCache.get(owner);
      const ccs = getComputedStyle(owner);
      const d = {};
      const cc = toHex(ccs.color);
      if (cc && cc !== color) d.color = cc;
      if (ccs.fontWeight !== cs.fontWeight) d.fontWeight = +ccs.fontWeight;
      if (ccs.fontStyle !== cs.fontStyle) d.fontStyle = ccs.fontStyle === 'italic' ? 'italic' : 'normal';
      if (firstFamily(ccs.fontFamily) !== family) d.fontFamily = firstFamily(ccs.fontFamily);
      if (parseFloat(ccs.fontSize) !== fs) d.fontSize = parseFloat(ccs.fontSize);
      if (/underline/.test(ccs.textDecorationLine) && !/underline/.test(cs.textDecorationLine)) d.underline = true;
      const key = Object.keys(d).length ? JSON.stringify(d) : '';
      styleCache.set(owner, key);
      return key;
    };
    const spans = [];
    let runStart = 0, runKey = diff(own[0]);
    for (let i = 1; i <= text.length; i++) {
      const k = i < text.length ? diff(own[i]) : null;
      if (k !== runKey) { if (runKey) spans.push({ start: runStart, end: i, ...JSON.parse(runKey) }); runStart = i; runKey = k; }
    }
    return {
      k: 'text', ...rectOf(r), text,
      font: family, size: fs, weight: +cs.fontWeight || 400, italic: cs.fontStyle === 'italic',
      lh: lineHeight(cs), ls: cs.letterSpacing === 'normal' ? 0 : parseFloat(cs.letterSpacing) || 0,
      color, align: /center/.test(cs.textAlign) ? 'center' : /right|end/.test(cs.textAlign) ? 'right' : 'left',
      case: textCase(cs.textTransform), underline: /underline/.test(cs.textDecorationLine), strike: /line-through/.test(cs.textDecorationLine),
      lines: text.split('\n').length,
      spans,
      opacity: +cs.opacity,
    };
  };

  /* ------------------------------ boxes ------------------------------ */
  let count = 0;
  const MAX = 6000;
  const radii = new Map(), gaps = new Map(), containers = new Map(), fixedEls = [];
  const box = (el, depth) => {
    if (count > MAX || depth > 60) return null;
    const cs = getComputedStyle(el);
    if (!visible(el, cs)) return null;
    const tag = el.tagName.toLowerCase();
    if (/^(script|style|noscript|template|head|meta|link)$/.test(tag)) return null;
    const r = el.getBoundingClientRect();
    if (cs.display !== 'contents' && (r.width < 1 || r.height < 1) && cs.overflow === 'visible' && !el.children.length) return null;
    count++;
    const base = rectOf(r);
    const opacity = +cs.opacity;
    const radius = parseFloat(cs.borderTopLeftRadius) || 0;
    if (radius > 0 && radius < 1000) radii.set(radius, (radii.get(radius) || 0) + 1);
    const mw = parseFloat(cs.maxWidth);
    if (mw >= 600 && mw <= 2000 && cs.marginLeft === cs.marginRight) containers.set(mw, (containers.get(mw) || 0) + 1);
    const gp = parseFloat(cs.rowGap || cs.gap); if (gp > 0 && /flex|grid/.test(cs.display)) gaps.set(gp, (gaps.get(gp) || 0) + 1);
    if ((cs.position === 'fixed' || cs.position === 'sticky') && r.width >= VW * 0.5 && r.top < 10) fixedEls.push(el);
    if (tag === 'img' || tag === 'picture' || tag === 'video' && el.poster) {
      const img = tag === 'picture' ? el.querySelector('img') : el;
      const src = tag === 'video' ? el.poster : img && (img.currentSrc || img.src);
      if (!src) return null;
      return { k: 'img', ...base, src: asset(new URL(src, document.baseURI).href, 'image'), fit: cs.objectFit === 'contain' ? 'fit' : cs.objectFit === 'fill' ? 'fill' : 'crop', radius, opacity, alt: clean(img && img.alt) };
    }
    if (tag === 'svg') {
      const clone = el.cloneNode(true);
      clone.setAttribute('width', String(base.w)); clone.setAttribute('height', String(base.h));
      if (!clone.getAttribute('xmlns')) clone.setAttribute('xmlns', 'http://www.w3.org/2000/svg');
      // currentColor resolves to the computed colour so the drawing keeps its ink outside the page.
      const ink = cs.color;
      clone.querySelectorAll('*').forEach((n) => { ['fill', 'stroke'].forEach((a) => { if (n.getAttribute(a) === 'currentColor') n.setAttribute(a, ink); }); });
      if (clone.getAttribute('fill') === 'currentColor' || !clone.getAttribute('fill') && cs.fill === 'currentcolor') clone.setAttribute('fill', ink);
      const markup = clone.outerHTML;
      return markup.length < 120000 ? { k: 'svg', ...base, svg: markup, opacity } : null;
    }
    if (tag === 'canvas' || tag === 'iframe') return { k: 'shot', ...base, opacity };
    const fills = [];
    const bg = toHex(cs.backgroundColor);
    if (bg) { fills.push({ type: 'solid', color: bg }); tallyColor(bg, 'bg', base.w * base.h); }
    if (cs.backgroundImage && cs.backgroundImage !== 'none') {
      splitTop(cs.backgroundImage).reverse().forEach((layer) => {
        if (layer.startsWith('url(')) { const u = urlsIn(layer)[0]; if (u) fills.push({ type: 'image', src: asset(u, 'image'), fit: cs.backgroundSize === 'contain' ? 'fit' : 'crop' }); }
        else { const g = gradient(layer); if (g) fills.push(g); }
      });
    }
    const strokes = [];
    const bw = parseFloat(cs.borderTopWidth) || 0;
    const uniform = bw > 0 && cs.borderTopStyle !== 'none' && ['Right', 'Bottom', 'Left'].every((s) => cs['border' + s + 'Width'] === cs.borderTopWidth && cs['border' + s + 'Color'] === cs.borderTopColor);
    if (uniform) { const c = toHex(cs.borderTopColor); if (c) { strokes.push({ color: c, width: bw }); tallyColor(c, 'border', 1); } }
    const sides = {};
    if (!uniform) ['Top', 'Right', 'Bottom', 'Left'].forEach((s) => { const w = parseFloat(cs['border' + s + 'Width']) || 0; const c = toHex(cs['border' + s + 'Color']); if (w > 0 && c && cs['border' + s + 'Style'] !== 'none') sides[s.toLowerCase()] = { width: w, color: c }; });
    const effects = shadows(cs.boxShadow);
    if (/blur\(/.test(cs.backdropFilter || '')) effects.push({ type: 'background-blur', radius: parseFloat(/blur\(([\d.]+)/.exec(cs.backdropFilter)[1]) || 8 });
    const node = { k: 'box', ...base, tag, fills, strokes, sides, effects, radius, opacity, clip: cs.overflow !== 'visible' || cs.overflowX !== 'visible', children: [] };
    if (el.id) node.id = el.id;
    const label = el.getAttribute('aria-label'); if (label) node.label = clean(label).slice(0, 60);
    if (tag === 'a' && el.href) node.href = el.href;
    if (/^(input|textarea|select)$/.test(tag)) {
      const v = el.value || el.placeholder || '';
      if (v) node.children.push({ k: 'text', x: base.x + (parseFloat(cs.paddingLeft) || 0), y: base.y, w: Math.max(1, base.w - (parseFloat(cs.paddingLeft) || 0) - (parseFloat(cs.paddingRight) || 0)), h: base.h, text: v, font: firstFamily(cs.fontFamily), size: parseFloat(cs.fontSize) || 16, weight: +cs.fontWeight || 400, lh: base.h / (parseFloat(cs.fontSize) || 16), ls: 0, color: toHex(el.value ? cs.color : getComputedStyle(el, '::placeholder').color) || toHex(cs.color), align: 'left', case: 'none', lines: 1, spans: [], opacity: 1, vcenter: true });
      return node;
    }
    if (isTextBlock(el)) {
      const t = textNode(el, cs);
      if (t) {
        // Padding etc. stay on the box; the text sits where the browser drew it.
        if (!fills.length && !strokes.length && !effects.length && !Object.keys(sides).length) return { ...t, href: node.href };
        node.children.push(t);
      }
      return node;
    }
    for (const c of el.childNodes) {
      if (c.nodeType === 3 && c.textContent.trim()) {
        // Loose text between blocks: its own text box at the range's position.
        const range = document.createRange(); range.selectNodeContents(c);
        const rr = range.getBoundingClientRect();
        if (rr.width > 0 && rr.height > 0) node.children.push({ k: 'text', ...rectOf(rr), text: clean(c.textContent), font: firstFamily(cs.fontFamily), size: parseFloat(cs.fontSize) || 16, weight: +cs.fontWeight || 400, lh: lineHeight(cs), ls: 0, color: toHex(cs.color), align: 'left', case: textCase(cs.textTransform), lines: 1, spans: [], opacity: 1 });
      } else if (c.nodeType === 1) {
        const b = box(c, depth + 1);
        if (b) node.children.push(b);
      }
    }
    ['::before', '::after'].forEach((p) => {
      const ps = getComputedStyle(el, p);
      if (!ps || ps.content === 'none' || ps.content === 'normal' || ps.display === 'none') return;
      const pbg = toHex(ps.backgroundColor);
      const w = parseFloat(ps.width), h = parseFloat(ps.height);
      if (pbg && w > 0 && h > 0 && ps.position === 'absolute') node.children[p === '::before' ? 'unshift' : 'push']({ k: 'box', x: base.x + (parseFloat(ps.left) || 0), y: base.y + (parseFloat(ps.top) || 0), w, h, tag: p, fills: [{ type: 'solid', color: pbg }], strokes: [], sides: {}, effects: [], radius: parseFloat(ps.borderTopLeftRadius) || 0, opacity: +ps.opacity, clip: false, children: [] });
    });
    // z-order: positioned children with a higher z-index paint later.
    return node;
  };

  /* ------------------------------ sections ------------------------------ */
  const docH = Math.max(document.documentElement.scrollHeight, document.body.scrollHeight);
  const big = (el) => { const r = el.getBoundingClientRect(); return r.height >= 40 && r.width >= VW * 0.5; };
  let container = document.body;
  for (let i = 0; i < 12; i++) {
    const kids = [...container.children].filter((c) => { const cs = getComputedStyle(c); return visible(c, cs) && big(c); });
    if (kids.length === 1 && kids[0].getBoundingClientRect().height >= docH * 0.6) container = kids[0];
    else break;
  }
  const sectionEls = [];
  const VH = window.innerHeight;
  const bigKids = (el) => [...el.children].filter((c) => { const cs = getComputedStyle(c); return visible(c, cs) && big(c) && cs.position !== 'fixed'; });
  // A block taller than ~1.5 screens whose big children cover most of it is opened up into those children.
  const split = (el, depth) => {
    const h = el.getBoundingClientRect().height;
    const kids = bigKids(el);
    const covered = kids.reduce((n, c) => n + c.getBoundingClientRect().height, 0);
    if (depth < 6 && kids.length >= 2 && h > Math.max(VH * 1.5, 1400) && covered >= h * 0.6) kids.forEach((c) => split(c, depth + 1));
    else if (depth < 6 && kids.length === 1 && h > Math.max(VH * 1.5, 1400)) split(kids[0], depth + 1);
    else sectionEls.push(el);
  };
  bigKids(container).forEach((c) => split(c, 0));
  const pathOf = (el) => { const parts = []; for (let e = el; e && e !== document.body; e = e.parentElement) { const p = e.parentElement; parts.unshift(e.tagName.toLowerCase() + (p ? ':nth-child(' + ([...p.children].indexOf(e) + 1) + ')' : '')); } return 'body > ' + parts.join(' > '); };
  const nameOf = (el, i) => {
    const h = el.querySelector('h1,h2,h3');
    const tag = el.tagName.toLowerCase();
    if (tag === 'header' || tag === 'nav' || el.querySelector('nav') && el.getBoundingClientRect().height < 160) return i === 0 ? 'Header' : 'Nav';
    if (tag === 'footer') return 'Footer';
    if (h && clean(h.innerText)) return clean(h.innerText).slice(0, 48);
    const first = clean(el.innerText).split(' ').slice(0, 6).join(' ');
    return el.getAttribute('aria-label') || el.id || first || tag + ' ' + (i + 1);
  };

  /* ------------------------------ copy ------------------------------ */
  const copyOf = (root) => {
    const out = [];
    const seen = new Set();
    root.querySelectorAll('h1,h2,h3,h4,h5,h6,p,li,a,button,label,blockquote,figcaption,dt,dd,td,th,span,small,strong,em').forEach((el) => {
      const cs = getComputedStyle(el);
      if (!visible(el, cs)) return;
      if (el.closest('script,style,noscript')) return;
      const tag = el.tagName.toLowerCase();
      // Leaf-ish only: a span inside a p is already in the p's text.
      if (/^(span|strong|em|small|a)$/.test(tag) && el.parentElement && el.parentElement.closest('h1,h2,h3,h4,h5,h6,p,li,button,label,blockquote,figcaption,dd,td,th')) return;
      if (tag === 'li' && el.querySelector('p,h3,h4')) return;
      const text = clean(el.innerText);
      if (!text || text.length > 2000 || seen.has(el)) return;
      if (/^(span|small|strong|em)$/.test(tag) && el.querySelector('p,h1,h2,h3,li')) return;
      seen.add(el);
      const item = { tag, text };
      if (tag === 'a' && el.href) item.href = el.getAttribute('href');
      if (out.length && out[out.length - 1].text === text) return;
      out.push(item);
    });
    root.querySelectorAll('img[alt]').forEach((img) => { const a = clean(img.alt); if (a) out.push({ tag: 'img', text: a }); });
    return out;
  };

  /* ------------------------------ sectionmap ------------------------------ */
  // Page order; a band above the first section (a header outside the flow) becomes its own section.
  sectionEls.sort((a, b) => a.getBoundingClientRect().top - b.getBoundingClientRect().top);
  const firstTop = sectionEls.length ? Math.round(sectionEls[0].getBoundingClientRect().top + sy) : 0;
  const headerEl = firstTop >= 40 ? [...document.querySelectorAll('header, nav, [role=banner]')].find((e) => { const r = e.getBoundingClientRect(); return r.height > 20 && r.top + sy < firstTop && visible(e, getComputedStyle(e)); }) : null;
  const sections = sectionEls.map((el, i) => {
    const r = rectOf(el.getBoundingClientRect());
    return { i, name: nameOf(el, i), tag: el.tagName.toLowerCase(), id: el.id || undefined, path: pathOf(el), ...r, copy: copyOf(el), html: el.outerHTML.length < 400000 ? el.outerHTML : el.outerHTML.slice(0, 400000) };
  });
  // The other viewport's sections, by element path: same parts of the page, measured here (mobile follows desktop).
  window.__archaSectionsAt = (list) => list.map((x) => {
    const el = document.querySelector(x.path);
    if (!el || !visible(el, getComputedStyle(el))) return null;
    const r = rectOf(el.getBoundingClientRect());
    if (r.h < 1) return null;
    return { i: x.i, name: x.name, tag: el.tagName.toLowerCase(), path: x.path, ...r, copy: copyOf(el), html: '' };
  }).filter(Boolean);
  if (headerEl) {
    sections.unshift({ i: -1, name: 'Header', tag: headerEl.tagName.toLowerCase(), path: pathOf(headerEl), x: 0, y: 0, w: VW, h: firstTop, copy: copyOf(headerEl), html: headerEl.outerHTML.slice(0, 400000) });
    sections.forEach((s, i) => { s.i = i; });
  }

  /* ------------------------------ layoutbox ------------------------------ */
  const layout = box(document.body, 0);
  /* ------------------------------ layoutdone ------------------------------ */

  /* ------------------------------ tokens ------------------------------ */
  const top = (m, n) => [...m].sort((a, b) => b[1] - a[1]).slice(0, n);
  const rootVars = {};
  for (const sheet of document.styleSheets) {
    let rules; try { rules = sheet.cssRules; } catch (e) { continue; }
    for (const rule of rules) if (rule.selectorText === ':root' || rule.selectorText === 'html') for (const p of rule.style) if (p.startsWith('--')) rootVars[p] = rule.style.getPropertyValue(p).trim();
  }
  const bodyCs = getComputedStyle(document.body);
  const tokens = {
    colors: top(colorTally, 24).map(([k, w]) => ({ use: k.split(' ')[0], hex: k.split(' ')[1], weight: Math.round(w) })),
    background: toHex(bodyCs.backgroundColor) || toHex(getComputedStyle(document.documentElement).backgroundColor) || '#ffffff',
    text: toHex(bodyCs.color),
    fonts: top(fontTally, 10).map(([k, chars]) => ({ family: k.slice(0, k.lastIndexOf(' ')), weight: +k.slice(k.lastIndexOf(' ') + 1), chars })),
    typeScale: top(sizeTally, 14).map(([size, chars]) => ({ size, chars })).sort((a, b) => b.size - a.size),
    containers: top(containers, 4).map(([width, uses]) => ({ width, uses })),
    radii: top(radii, 8).map(([radius, uses]) => ({ radius, uses })),
    gaps: top(gaps, 8).map(([gap, uses]) => ({ gap, uses })),
    cssVariables: rootVars,
  };

  /* ------------------------------ fonts ------------------------------ */
  const fontFaces = [];
  const sheets = [];
  const inlineCss = [];
  for (const sheet of document.styleSheets) {
    if (sheet.href) sheets.push(sheet.href);
    else if (sheet.ownerNode && sheet.ownerNode.textContent) inlineCss.push(sheet.ownerNode.textContent);
    let rules; try { rules = sheet.cssRules; } catch (e) { continue; }
    for (const rule of rules) if (rule.type === 5) {
      const src = rule.style.getPropertyValue('src');
      fontFaces.push({ family: firstFamily(rule.style.getPropertyValue('font-family')), weight: rule.style.getPropertyValue('font-weight') || '400', style: rule.style.getPropertyValue('font-style') || 'normal', urls: urlsIn(src).map((u) => (asset(new URL(u, sheet.href || document.baseURI).href, 'font'), new URL(u, sheet.href || document.baseURI).href)) });
    }
  }
  const meta = (n) => { const m = document.querySelector('meta[name="' + n + '"],meta[property="' + n + '"]'); return m ? m.getAttribute('content') : undefined; };
  const icon = document.querySelector('link[rel~="icon"]');
  if (icon && icon.href) asset(icon.href, 'icon');
  if (meta('og:image')) asset(new URL(meta('og:image'), document.baseURI).href, 'image');

  const __out = JSON.stringify({
    url: location.href, title: document.title, lang: document.documentElement.lang || undefined,
    description: meta('description') || meta('og:description'),
    viewport: { width: VW, height: window.innerHeight }, height: docH,
    fixed: fixedEls.slice(0, 3).map((el) => ({ tag: el.tagName.toLowerCase(), ...rectOf(el.getBoundingClientRect()) })),
    sections, tokens, fontFaces, sheets, inlineCss,
    assets: [...assets].map(([url, kind]) => ({ url, kind })),
    layout, boxes: count, truncated: count > MAX,
  });
  window.__archaCapture = __out;
  return __out.length;
})()`;
