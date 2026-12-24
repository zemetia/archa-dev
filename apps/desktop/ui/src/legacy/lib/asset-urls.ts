import { ASSET_SCHEME } from '@archa/schema';
import { getPlatform } from '@archa/platform'; // TAURI-PORT:
import { notifyImagesChanged, setImageResolver } from '@archa/render';
import { useStore } from './store';

// TAURI-PORT: cache blob URLs loaded through @archa/platform documents.readAsset().
const tauriAssetCache = new Map<string, string>();
const tauriAssetInFlight = new Map<string, Promise<string>>();

function mimeForAsset(src: string): string {
  const clean = src.split(/[?#]/)[0]?.toLowerCase() ?? '';
  if (clean.endsWith('.svg')) return 'image/svg+xml';
  if (clean.endsWith('.jpg') || clean.endsWith('.jpeg')) return 'image/jpeg';
  if (clean.endsWith('.webp')) return 'image/webp';
  if (clean.endsWith('.gif')) return 'image/gif';
  if (clean.endsWith('.avif')) return 'image/avif';
  return 'image/png';
}

/** Reads an `asset:` image through Stage 2 `read_asset` when running in Tauri. */
export async function resolveAssetUrl(src: string, docId?: string | null): Promise<string> {
  if (!src.startsWith(ASSET_SCHEME) || getPlatform().kind !== 'tauri') {
    return assetUrl(src, docId);
  }
  const targetDoc = docId ?? useStore.getState().activeDocId;
  if (!targetDoc) return src;
  const key = `${targetDoc}::${src}`;
  const cached = tauriAssetCache.get(key);
  if (cached) return cached;
  const pending = tauriAssetInFlight.get(key);
  if (pending) return pending;
  const job = (async () => {
    try {
      const bytes = await getPlatform().documents.readAsset(targetDoc, src);
      const url = URL.createObjectURL(new Blob([bytes], { type: mimeForAsset(src) }));
      tauriAssetCache.set(key, url);
      notifyImagesChanged();
      return url;
    } finally {
      tauriAssetInFlight.delete(key);
    }
  })();
  tauriAssetInFlight.set(key, job);
  return job;
}

const SAFE_DATA_IMAGE_RE = /^data:image\/(png|jpe?g|webp|gif|avif|bmp|x-icon|svg\+xml)[;,]/i;
const REMOTE_HTTP_RE = /^https?:\/\//i;
const ANY_SCHEME_RE = /^[a-z][a-z0-9+.-]*:/i;

/**
 * Pure URL resolver for non-`asset:` image sources.
 * In Tauri, `archa-asset://` is not registered: `https://`/`http://` URLs pass straight through
 * (allowed by the Tauri CSP `img-src` without creating an open proxy / SSRF surface), safe
 * `data:image/*` and `blob:` URLs are allowed, and dangerous schemes (`javascript:`, `vbscript:`,
 * `file:`, `data:text/html`, etc.) are rejected by returning `''`.
 */
export function resolveImageSrc(src: string, platformKind: 'tauri' | 'electron' | 'web'): string {
  const trimmed = src.trim();
  if (!trimmed) return '';
  if (REMOTE_HTTP_RE.test(trimmed)) {
    try {
      const parsed = new URL(trimmed);
      if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') return '';
      // Electron routes remote images through its registered `archa-asset://remote/` handler for CORS.
      if (platformKind === 'electron') return `archa-asset://remote/${encodeURIComponent(trimmed)}`;
      return trimmed;
    } catch {
      return '';
    }
  }
  if (/^data:/i.test(trimmed)) {
    return SAFE_DATA_IMAGE_RE.test(trimmed) ? trimmed : '';
  }
  if (/^blob:/i.test(trimmed)) {
    return trimmed;
  }
  if (ANY_SCHEME_RE.test(trimmed)) {
    return '';
  }
  return trimmed;
}

/*
 * Where an image source loads from in this window (blueprint FILE_FORMATS/01 → Data folder).
 * `asset:` references resolve inside their document's `<name>-data/assets/` (chat attachments: inside
 * `<name>-data/`). In Tauri, `asset:` loads asynchronously through `read_asset` into a cached blob URL
 * and web images load directly over `https:`/`http:` (no unregistered `archa-asset://` URLs).
 */
export function assetUrl(src: string, docId?: string | null, root: 'assets' | 'data' = 'assets'): string {
  const kind = getPlatform().kind;
  if (src.startsWith(ASSET_SCHEME)) {
    const { docs, activeDocId } = useStore.getState();
    const targetDoc = docId ?? activeDocId;
    // TAURI-PORT: return cached Tauri blob URL if loaded, triggering async load on cache miss.
    if (kind === 'tauri') {
      if (!targetDoc) return '';
      const key = `${targetDoc}::${src}`;
      const cached = tauriAssetCache.get(key);
      if (cached) return cached;
      void resolveAssetUrl(src, targetDoc).catch(() => undefined);
      return '';
    }
    const doc = docs.find((d) => d.id === targetDoc);
    const dir = root === 'data' ? doc?.dataDir : doc?.assetDir;
    return dir ? `archa-asset://file/${encodeURIComponent(`${dir}/${src.slice(ASSET_SCHEME.length)}`)}` : src;
  }
  return resolveImageSrc(src, kind);
}

export function installImageResolver(): void {
  setImageResolver((src, doc) => assetUrl(src, doc?.meta.id));
}
