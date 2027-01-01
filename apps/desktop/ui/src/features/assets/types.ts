import type {
  AssetEntry,
  AssetKind,
  FolderNode,
  Origin as AssetOrigin,
  Sort as AssetSort,
} from '@archa/bindings';

export type { AssetEntry, AssetKind, AssetOrigin, AssetSort, FolderNode };

export type ViewMode = 'grid' | 'list';

/** How a click changes the selection. */
export type SelectMode = 'single' | 'toggle' | 'range';

export interface Crumb {
  label: string;
  /** Library path of the folder, '' for the root. */
  path: string;
}

/** One row of the flattened folder tree. */
export interface TreeRow {
  node: FolderNode;
  depth: number;
  expanded: boolean;
  hasChildren: boolean;
}

export interface VisibleRange {
  /** First and last index (exclusive) to render. */
  start: number;
  end: number;
  /** Spacer heights so the scrollbar stays the right size. */
  padTop: number;
  padBottom: number;
}
