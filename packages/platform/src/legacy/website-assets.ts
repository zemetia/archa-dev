/**
 * Where each picture of a website lives inside the site. The v1 website exporter asks for a path per picture
 * source (`assetPath`); `null` leaves the source as it is. Pictures the app can read (`asset:` files,
 * `data:` URLs, public http(s) URLs) are copied into `assets/images/`; the same source always gets the same
 * path and two different sources never share one.
 */
const EXT_BY_MIME: Record<string, string> = {
  'image/png': 'png',
  'image/jpeg': 'jpg',
  'image/jpg': 'jpg',
  'image/gif': 'gif',
  'image/webp': 'webp',
  'image/svg+xml': 'svg',
  'image/avif': 'avif',
};

const KNOWN_EXT = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'avif']);

function extOfUrl(url: string): string {
  const clean = url.split(/[?#]/)[0] ?? '';
  const dot = clean.lastIndexOf('.');
  const ext = dot >= 0 ? clean.slice(dot + 1).toLowerCase() : '';
  return KNOWN_EXT.has(ext) ? ext : 'jpg';
}

const safeName = (s: string) => s.replace(/[^A-Za-z0-9._-]+/g, '-').replace(/^-+|-+$/g, '') || 'image';

export function createAssetPather(): (src: string) => string | null {
  const byPath = new Map<string, string>();
  const bySrc = new Map<string, string>();
  let counter = 0;
  const claim = (src: string, wanted: string): string => {
    let path = wanted;
    const dot = wanted.lastIndexOf('.');
    while (byPath.has(path) && byPath.get(path) !== src) {
      counter += 1;
      path = `${wanted.slice(0, dot)}-${counter}${wanted.slice(dot)}`;
    }
    byPath.set(path, src);
    bySrc.set(src, path);
    return path;
  };
  return (src) => {
    const known = bySrc.get(src);
    if (known) return known;
    if (src.startsWith('asset:')) {
      const base = src.slice(src.lastIndexOf('/') + 1);
      return claim(src, `assets/images/${safeName(base)}`);
    }
    if (src.startsWith('data:')) {
      const mime = /^data:([^;,]+)/.exec(src)?.[1]?.toLowerCase() ?? '';
      counter += 1;
      return claim(src, `assets/images/image-${counter}.${EXT_BY_MIME[mime] ?? 'png'}`);
    }
    if (/^https?:\/\//i.test(src)) {
      counter += 1;
      return claim(src, `assets/images/remote-${counter}.${extOfUrl(src)}`);
    }
    return null;
  };
}
