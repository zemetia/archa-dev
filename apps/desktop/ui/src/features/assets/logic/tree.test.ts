import type { FolderNode } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { ancestorsOf, flattenTree } from './tree';

const tree: FolderNode = {
  name: 'Assets',
  path: '',
  count: 10,
  children: [
    {
      name: 'audio',
      path: 'audio',
      count: 2,
      children: [],
    },
    {
      name: 'brand',
      path: 'brand',
      count: 8,
      children: [
        {
          name: 'logos',
          path: 'brand/logos',
          count: 3,
          children: [],
        },
      ],
    },
  ],
};

describe('flattenTree', () => {
  it('shows only root when collapsed', () => {
    expect(flattenTree(tree, new Set())).toEqual([
      { node: tree, depth: 0, expanded: false, hasChildren: true },
    ]);
  });

  it('expands only nodes in the expanded set while preserving child order', () => {
    const rows = flattenTree(tree, new Set(['']));
    expect(rows.map((r) => ({ path: r.node.path, depth: r.depth, expanded: r.expanded }))).toEqual([
      { path: '', depth: 0, expanded: true },
      { path: 'audio', depth: 1, expanded: false },
      { path: 'brand', depth: 1, expanded: false },
    ]);

    const deepRows = flattenTree(tree, new Set(['', 'brand']));
    expect(deepRows.map((r) => ({ path: r.node.path, depth: r.depth }))).toEqual([
      { path: '', depth: 0 },
      { path: 'audio', depth: 1 },
      { path: 'brand', depth: 1 },
      { path: 'brand/logos', depth: 2 },
    ]);
  });
});

describe('ancestorsOf', () => {
  it('returns root and all ancestor folders', () => {
    expect(ancestorsOf('')).toEqual(['']);
    expect(ancestorsOf('brand')).toEqual(['']);
    expect(ancestorsOf('brand/logos/dark')).toEqual(['', 'brand', 'brand/logos']);
  });
});
