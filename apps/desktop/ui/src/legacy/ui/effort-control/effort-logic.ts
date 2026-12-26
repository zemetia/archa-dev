/* Pure geometry, labels and keyboard navigation for the reusable EffortControl. */

export const DEFAULT_EFFORT_LABELS: Readonly<Record<string, string>> = {
  low: 'Low',
  medium: 'Med',
  high: 'High',
  xhigh: 'Extra',
  max: 'Max',
};

export interface EffortOption {
  value: string;
  label: string;
}

/** Formats a single level key into its short display label. */
export const effortLabel = (level: string, labels: Readonly<Record<string, string>> = DEFAULT_EFFORT_LABELS): string =>
  labels[level] ?? level;

/** Normalizes string level IDs or explicit `{ value, label }` entries into `EffortOption[]`. */
export function normalizeEffortOptions(
  levels: readonly (string | EffortOption)[],
  labels: Readonly<Record<string, string>> = DEFAULT_EFFORT_LABELS,
): EffortOption[] {
  return levels.map((item) =>
    typeof item === 'string' ? { value: item, label: effortLabel(item, labels) } : item,
  );
}

/** Horizontal centre of each dot as a percentage of the width: (i + 0.5) / n. */
export const dotCenters = (n: number): number[] =>
  Array.from({ length: n }, (_, i) => ((i + 0.5) / n) * 100);

/** Level index for a pointer at `fraction` (0..1) of the width: the segment it falls in. */
export function levelAtFraction(fraction: number, n: number): number {
  if (n <= 0) return 0;
  const f = Number.isFinite(fraction) ? fraction : 0;
  return Math.min(n - 1, Math.max(0, Math.floor(f * n)));
}

/** Level index for a pointer at `clientX` over a track starting at `left` and `width` wide. */
export const levelAtPointer = (clientX: number, left: number, width: number, n: number): number =>
  levelAtFraction(width > 0 ? (clientX - left) / width : 0, n);

/** Share (0..1) of the span between the first and last dot that is filled up to level `index`. */
export const fillShare = (index: number, n: number): number =>
  n <= 1 ? 0 : Math.min(1, Math.max(0, index / (n - 1)));

/** Keyboard navigation for slider / segmented effort controls; null for unhandled keys. */
export function sliderKey(key: string, index: number, n: number): number | null {
  if (n <= 0) return null;
  const last = n - 1;
  switch (key) {
    case 'ArrowLeft':
    case 'ArrowDown':
      return Math.max(0, index - 1);
    case 'ArrowRight':
    case 'ArrowUp':
      return Math.min(last, index + 1);
    case 'Home':
      return 0;
    case 'End':
      return last;
    default:
      return null;
  }
}
