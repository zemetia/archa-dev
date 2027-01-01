import type { AssetKind, Sort as AssetSort } from '@archa/bindings';

export const KIND_CHIPS: ReadonlyArray<{ kind: AssetKind; label: string }> = [
  { kind: 'image', label: 'Image' },
  { kind: 'svg', label: 'SVG' },
  { kind: 'video', label: 'Video' },
  { kind: 'audio', label: 'Audio' },
  { kind: 'model3d', label: '3D model' },
  { kind: 'texture', label: 'Texture' },
  { kind: 'font', label: 'Font' },
];

export const SORT_OPTIONS: ReadonlyArray<{ value: AssetSort; label: string }> = [
  { value: 'nameAsc', label: 'Name A–Z' },
  { value: 'nameDesc', label: 'Name Z–A' },
  { value: 'newest', label: 'Newest' },
  { value: 'oldest', label: 'Oldest' },
  { value: 'largest', label: 'Largest' },
  { value: 'smallest', label: 'Smallest' },
];

/** Adds `kind` when missing, or removes it when already active. */
export function toggleKind(kinds: AssetKind[], kind: AssetKind): AssetKind[] {
  return kinds.includes(kind) ? kinds.filter((item) => item !== kind) : [...kinds, kind];
}
