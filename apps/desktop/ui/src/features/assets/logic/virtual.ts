import type { VisibleRange } from '../types';

/** Computes the slice of virtualised rows to render plus spacer heights. */
export function visibleRange(
  scrollTop: number,
  viewportHeight: number,
  rowHeight: number,
  total: number,
  overscan = 4,
): VisibleRange {
  if (total <= 0 || rowHeight <= 0 || !Number.isFinite(rowHeight)) {
    return { start: 0, end: 0, padTop: 0, padBottom: 0 };
  }

  const safeScroll = Math.max(0, Number.isFinite(scrollTop) ? scrollTop : 0);
  const safeViewport = Math.max(0, Number.isFinite(viewportHeight) ? viewportHeight : 0);
  const safeOverscan = Math.max(0, Math.floor(overscan));

  const first = Math.floor(safeScroll / rowHeight);
  const last = Math.ceil((safeScroll + safeViewport) / rowHeight);

  const start = Math.max(0, first - safeOverscan);
  const end = Math.min(total, Math.max(start, last + safeOverscan));

  return {
    start,
    end,
    padTop: start * rowHeight,
    padBottom: (total - end) * rowHeight,
  };
}

/** Number of columns that fit in `width` given `cell` width and `gap` (always >= 1). */
export function gridColumns(width: number, cell: number, gap: number): number {
  if (!Number.isFinite(width) || !Number.isFinite(cell) || cell <= 0) return 1;
  const safeGap = Math.max(0, Number.isFinite(gap) ? gap : 0);
  const safeWidth = Math.max(0, width);
  return Math.max(1, Math.floor((safeWidth + safeGap) / (cell + safeGap)));
}
