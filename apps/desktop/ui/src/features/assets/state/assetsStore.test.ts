import type { AssetEntry, FolderNode } from '@archa/bindings';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../api/assetsApi', () => ({
  loadTree: vi.fn(),
  queryAssets: vi.fn(),
  makeFolder: vi.fn(),
  renameAsset: vi.fn(),
  moveAsset: vi.fn(),
  removeAsset: vi.fn(),
  assetUsage: vi.fn(),
  importAsset: vi.fn(),
  readAsset: vi.fn(),
  thumbnailOf: vi.fn(),
  absPathOf: vi.fn(),
  pickFiles: vi.fn(),
  onFilesDropped: vi.fn(() => () => undefined),
}));

import * as assetsApi from '../api/assetsApi';
import { useAssetsStore } from './assetsStore';

const sampleTree: FolderNode = {
  name: 'Assets',
  path: '',
  count: 2,
  children: [{ name: 'brand', path: 'brand', count: 1, children: [] }],
};

const sampleEntry = (path: string): AssetEntry => ({
  path,
  kind: 'image',
  origin: 'imported',
  size: 1024,
  sha256: `sha-${path}`,
  addedAt: 1_700_000_000,
});

function resetStore(): void {
  useAssetsStore.setState({
    tree: null,
    folder: '',
    entries: [],
    text: '',
    kinds: [],
    origin: null,
    sort: 'nameAsc',
    view: 'grid',
    selected: [],
    anchor: null,
    expanded: [''],
    loading: false,
    error: null,
    busy: false,
  });
}

describe('useAssetsStore', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStore();
    vi.mocked(assetsApi.loadTree).mockResolvedValue(sampleTree);
    vi.mocked(assetsApi.queryAssets).mockResolvedValue([sampleEntry('hero.png')]);
  });

  it('refresh loads tree and entries for current folder', async () => {
    await useAssetsStore.getState().refresh();

    expect(assetsApi.loadTree).toHaveBeenCalledTimes(1);
    expect(assetsApi.queryAssets).toHaveBeenCalledWith({
      folder: '',
      recursive: true,
      text: '',
      filter: { kinds: [], origin: null },
      sort: 'nameAsc',
    });
    expect(useAssetsStore.getState().tree).toEqual(sampleTree);
    expect(useAssetsStore.getState().entries).toEqual([sampleEntry('hero.png')]);
    expect(useAssetsStore.getState().loading).toBe(false);
    expect(useAssetsStore.getState().error).toBeNull();
  });

  it('openFolder changes folder and reloads', async () => {
    vi.mocked(assetsApi.queryAssets).mockResolvedValue([sampleEntry('brand/logo.png')]);
    await useAssetsStore.getState().openFolder('brand');

    expect(useAssetsStore.getState().folder).toBe('brand');
    expect(assetsApi.queryAssets).toHaveBeenCalledWith({
      folder: 'brand',
      recursive: false,
      text: '',
      filter: { kinds: [], origin: null },
      sort: 'nameAsc',
    });
    expect(useAssetsStore.getState().entries).toEqual([sampleEntry('brand/logo.png')]);
  });

  it('setText switches to recursive search across the whole library', async () => {
    useAssetsStore.setState({ folder: 'brand' });
    await useAssetsStore.getState().setText('logo');

    expect(assetsApi.queryAssets).toHaveBeenCalledWith({
      folder: '',
      recursive: true,
      text: 'logo',
      filter: { kinds: [], origin: null },
      sort: 'nameAsc',
    });
  });

  it('importPaths imports into current folder, refreshes and selects new entries', async () => {
    useAssetsStore.setState({ folder: 'brand' });
    const imported = sampleEntry('brand/new.png');
    vi.mocked(assetsApi.importAsset).mockResolvedValue(imported);
    vi.mocked(assetsApi.queryAssets).mockResolvedValue([imported]);

    await useAssetsStore.getState().importPaths(['/tmp/new.png']);

    expect(assetsApi.importAsset).toHaveBeenCalledWith('/tmp/new.png', 'brand');
    expect(assetsApi.queryAssets).toHaveBeenCalledTimes(1);
    expect(useAssetsStore.getState().selected).toEqual(['brand/new.png']);
    expect(useAssetsStore.getState().anchor).toBe('brand/new.png');
    expect(useAssetsStore.getState().busy).toBe(false);
  });

  it('sets error instead of throwing when the api rejects', async () => {
    vi.mocked(assetsApi.queryAssets).mockRejectedValue(new Error('Disk offline'));

    await expect(useAssetsStore.getState().refresh()).resolves.toBeUndefined();
    expect(useAssetsStore.getState().error).toBe('Disk offline');
    expect(useAssetsStore.getState().loading).toBe(false);
  });

  it('rename of the open folder updates folder path', async () => {
    useAssetsStore.setState({ folder: 'brand', expanded: ['', 'brand'] });
    vi.mocked(assetsApi.renameAsset).mockResolvedValue('identity');

    await useAssetsStore.getState().rename('brand', 'identity');

    expect(assetsApi.renameAsset).toHaveBeenCalledWith('brand', 'identity');
    expect(useAssetsStore.getState().folder).toBe('identity');
    expect(useAssetsStore.getState().expanded).toContain('identity');
  });

  it('usageOf returns deduplicated video usages', async () => {
    vi.mocked(assetsApi.assetUsage)
      .mockResolvedValueOnce([
        { videoId: 'v1', videoName: 'Promo' },
        { videoId: 'v2', videoName: 'Teaser' },
      ])
      .mockResolvedValueOnce([{ videoId: 'v1', videoName: 'Promo' }]);

    const uses = await useAssetsStore.getState().usageOf(['a.png', 'b.png']);
    expect(uses).toEqual([
      { videoId: 'v1', videoName: 'Promo' },
      { videoId: 'v2', videoName: 'Teaser' },
    ]);
  });

  it('ignores responses from older refresh calls', async () => {
    let resolveFirst!: (value: AssetEntry[]) => void;
    let resolveSecond!: (value: AssetEntry[]) => void;

    vi.mocked(assetsApi.queryAssets)
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolveFirst = resolve;
          }),
      )
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolveSecond = resolve;
          }),
      );

    const p1 = useAssetsStore.getState().refresh();
    const p2 = useAssetsStore.getState().refresh();

    resolveSecond([sampleEntry('second.png')]);
    await p2;
    resolveFirst([sampleEntry('first.png')]);
    await p1;

    expect(useAssetsStore.getState().entries).toEqual([sampleEntry('second.png')]);
  });
});
