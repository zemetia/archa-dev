import type { AssetEntry } from '@archa/bindings';
import { queryAssets } from './assetsApi';

/**
 * Looks up a single asset entry by its library-relative path.
 * Returns `null` when no matching entry exists in the library index.
 */
export async function lookupAsset(path: string): Promise<AssetEntry | null> {
  const normalized = path.replaceAll('\\', '/').trim();
  if (!normalized) return null;
  const slash = normalized.lastIndexOf('/');
  const folder = slash >= 0 ? normalized.slice(0, slash) : '';
  const name = slash >= 0 ? normalized.slice(slash + 1) : normalized;
  const rows = await queryAssets({
    folder,
    recursive: false,
    text: name,
    filter: { kinds: [], origin: null },
    sort: 'nameAsc',
  });
  return rows.find((entry) => entry.path === normalized) ?? null;
}
