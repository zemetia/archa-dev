import type { AssetEntry, AssetQuery, AssetUse, FolderNode } from '@archa/bindings';
import { getPlatform, type Unsubscribe } from '@archa/platform';

function toError(err: unknown, fallback: string): Error {
  if (err instanceof Error) return err;
  if (typeof err === 'string' && err.trim().length > 0) return new Error(err);
  if (typeof err === 'object' && err !== null && 'message' in err) {
    const msg = (err as { message?: unknown }).message;
    if (typeof msg === 'string' && msg.trim().length > 0) return new Error(msg);
  }
  return new Error(fallback);
}

export async function loadTree(): Promise<FolderNode> {
  try {
    return await getPlatform().assets.tree();
  } catch (err) {
    throw toError(err, 'Failed to load asset folder tree');
  }
}

export async function queryAssets(query: AssetQuery): Promise<AssetEntry[]> {
  try {
    return await getPlatform().assets.query(query);
  } catch (err) {
    throw toError(err, 'Failed to query assets');
  }
}

export async function makeFolder(path: string): Promise<void> {
  try {
    await getPlatform().assets.mkdir(path);
  } catch (err) {
    throw toError(err, `Failed to create folder "${path}"`);
  }
}

export async function renameAsset(path: string, newName: string): Promise<string> {
  try {
    return await getPlatform().assets.rename(path, newName);
  } catch (err) {
    throw toError(err, `Failed to rename "${path}"`);
  }
}

export async function moveAsset(path: string, destFolder: string): Promise<string> {
  try {
    return await getPlatform().assets.move(path, destFolder);
  } catch (err) {
    throw toError(err, `Failed to move "${path}"`);
  }
}

export async function removeAsset(path: string): Promise<number> {
  try {
    return await getPlatform().assets.remove(path);
  } catch (err) {
    throw toError(err, `Failed to remove "${path}"`);
  }
}

export async function assetUsage(path: string): Promise<AssetUse[]> {
  try {
    return await getPlatform().assets.usage(path);
  } catch (err) {
    throw toError(err, `Failed to check usage for "${path}"`);
  }
}

export async function importAsset(sourcePath: string, folder?: string): Promise<AssetEntry> {
  try {
    return await getPlatform().assets.importFile(sourcePath, folder);
  } catch (err) {
    throw toError(err, `Failed to import "${sourcePath}"`);
  }
}

export async function readAsset(path: string): Promise<ArrayBuffer> {
  try {
    return await getPlatform().assets.read(path);
  } catch (err) {
    throw toError(err, `Failed to read "${path}"`);
  }
}

export async function thumbnailOf(path: string): Promise<ArrayBuffer> {
  try {
    return await getPlatform().assets.thumbnail(path);
  } catch (err) {
    throw toError(err, `Failed to load thumbnail for "${path}"`);
  }
}

export async function absPathOf(path: string): Promise<string> {
  try {
    return await getPlatform().assets.absPath(path);
  } catch (err) {
    throw toError(err, `Failed to resolve absolute path for "${path}"`);
  }
}

export async function pickFiles(): Promise<string[]> {
  try {
    return await getPlatform().assets.pickFiles();
  } catch (err) {
    throw toError(err, 'Failed to open file picker');
  }
}

export function onFilesDropped(cb: (paths: string[]) => void): Unsubscribe {
  return getPlatform().assets.onFilesDropped(cb);
}

/** Reveals an absolute path in the OS file manager. */
export function showInFolder(absPath: string): Promise<void> {
  return getPlatform().files.showInFolder(absPath);
}
