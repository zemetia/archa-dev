import { ASSET_SCHEME } from '@archa/schema';
import { getPlatform } from '@archa/platform'; // TAURI-PORT:
import { setImageResolver } from '@archa/render';
import { useStore } from './store';

// TAURI-PORT: cache blob URLs loaded through @archa/platform documents.readAsset().
const tauriAssetCache = new Map<string, string>();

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
  const bytes = await getPlatform().documents.readAsset(targetDoc, src);
  const url = URL.createObjectURL(new Blob([bytes]));
  tauriAssetCache.set(key, url);
  return url;
}

/*
 * Where an image source loads from in this window (blueprint FILE_FORMATS/01 → Data folder).
 * `asset:` references resolve inside their document's `<name>-data/assets/` (chat attachments: inside
 * `<name>-data/`); web images go through the host proxy so they carry CORS headers. Both are served by
 * main's `archa-asset://` protocol.
 */
export function assetUrl(src: string, docId?: string | null, root: 'assets' | 'data' = 'assets'): string {
  if (src.startsWith(ASSET_SCHEME)) {
    const { docs, activeDocId } = useStore.getState();
    const targetDoc = docId ?? activeDocId;
    // TAURI-PORT: return cached Tauri blob URL if loaded, triggering async load on cache miss.
    if (getPlatform().kind === 'tauri' && targetDoc) {
      const key = `${targetDoc}::${src}`;
      const cached = tauriAssetCache.get(key);
      if (cached) return cached;
      void resolveAssetUrl(src, targetDoc).catch(() => undefined);
    }
    const doc = docs.find((d) => d.id === targetDoc);
    const dir = root === 'data' ? doc?.dataDir : doc?.assetDir;
    return dir ? `archa-asset://file/${encodeURIComponent(`${dir}/${src.slice(ASSET_SCHEME.length)}`)}` : src;
  }
  if (/^https?:\/\//i.test(src)) return `archa-asset://remote/${encodeURIComponent(src)}`;
  return src;
}

export function installImageResolver(): void {
  setImageResolver((src, doc) => assetUrl(src, doc?.meta.id));
}
