import type { SelectMode } from '../types';

export interface SelectionResult {
  selected: string[];
  anchor: string;
}

/** Computes the next selection and anchor after clicking `clicked`. */
export function applySelection(
  current: string[],
  clicked: string,
  mode: SelectMode,
  ordered: string[],
  anchor: string | null,
): SelectionResult {
  if (mode === 'single') {
    return { selected: [clicked], anchor: clicked };
  }

  if (mode === 'toggle') {
    const exists = current.includes(clicked);
    const next = exists ? current.filter((item) => item !== clicked) : [...current, clicked];
    return { selected: next, anchor: clicked };
  }

  if (anchor !== null) {
    const anchorIndex = ordered.indexOf(anchor);
    const clickedIndex = ordered.indexOf(clicked);
    if (anchorIndex !== -1 && clickedIndex !== -1) {
      const start = Math.min(anchorIndex, clickedIndex);
      const end = Math.max(anchorIndex, clickedIndex);
      return { selected: ordered.slice(start, end + 1), anchor };
    }
  }

  return { selected: [clicked], anchor: clicked };
}
