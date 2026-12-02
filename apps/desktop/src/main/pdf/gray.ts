/* Grayscale PDF (blueprint RENDERING/05): images turn gray when encoded; this does the CSS colours before printing. */

/** Grayscale for the vector side: every #hex and rgb() colour in the markup becomes its luminance. */
export function grayCss(html: string): string {
  const l = (r: number, g: number, b: number) => Math.round(0.2126 * r + 0.7152 * g + 0.0722 * b);
  const h2 = (n: number) => n.toString(16).padStart(2, '0');
  return html
    .replace(/#([0-9a-f]{6})([0-9a-f]{2})?\b/gi, (_, c: string, a: string | undefined) => { const v = h2(l(parseInt(c.slice(0, 2), 16), parseInt(c.slice(2, 4), 16), parseInt(c.slice(4, 6), 16))); return `#${v}${v}${v}${a ?? ''}`; })
    .replace(/rgba?\((\d+),\s*(\d+),\s*(\d+)/g, (m, r: string, g: string, b: string) => { const v = l(+r, +g, +b); return `${m.startsWith('rgba') ? 'rgba' : 'rgb'}(${v}, ${v}, ${v}`; });
}
