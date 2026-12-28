import type { GlossaryEntry, GlossarySummary } from '@archa/platform';

export type GlossaryExpandMode = 'compact' | 'full';

/** Badge label displayed inline in the chat composer. */
export function formatGlossaryBadgeLabel(
  entry: Pick<GlossaryEntry | GlossarySummary, 'term'>,
): string {
  return entry.term.trim();
}

/**
 * Expands a glossary badge into model-ready text when sending a message.
 * - `compact` (default): term + definition + prompt_snippet
 * - `full`: adds avoid guidance, aliases, and category metadata
 */
export function formatGlossaryExpansion(
  entry: GlossaryEntry,
  mode: GlossaryExpandMode = 'compact',
): string {
  const lines = [
    `**${entry.term}** (${entry.id})`,
    `Definition: ${entry.definition}`,
    `Guidance: ${entry.prompt_snippet}`,
  ];
  if (mode === 'full') {
    lines.push(`Avoid: ${entry.avoid}`);
    if (entry.aliases.length > 0) {
      lines.push(`Aliases: ${entry.aliases.join(', ')}`);
    }
    if (entry.tags.length > 0) {
      lines.push(`Tags: ${entry.tags.join(', ')}`);
    }
  }
  return lines.join('\n');
}

/** Toggles an ID inside an ordered selection list without mutating the input. */
export function toggleSelectedId(selected: readonly string[], id: string): string[] {
  if (selected.includes(id)) {
    return selected.filter((item) => item !== id);
  }
  return [...selected, id];
}

/** Humanizes a kebab-case category slug (e.g. `svg-vector` -> `SVG Vector`). */
export function formatCategoryLabel(slug: string): string {
  const acronyms = new Set(['svg', 'ux', 'ui', 'db', 'sql', 'nosql', 'api']);
  return slug
    .split('-')
    .filter(Boolean)
    .map((part) => {
      const lower = part.toLowerCase();
      if (lower === 'nosql') return 'NoSQL';
      if (acronyms.has(lower)) return lower.toUpperCase();
      return lower.charAt(0).toUpperCase() + lower.slice(1);
    })
    .join(' ');
}

export interface VirtualWindow {
  startIndex: number;
  endIndex: number;
  offsetTop: number;
  totalHeight: number;
}

/** Computes the visible slice for a fixed-height virtualized list. */
export function computeVirtualWindow(
  total: number,
  scrollTop: number,
  viewportHeight: number,
  itemHeight: number,
  overscan = 4,
): VirtualWindow {
  if (total <= 0 || itemHeight <= 0) {
    return { startIndex: 0, endIndex: 0, offsetTop: 0, totalHeight: 0 };
  }
  const safeScroll = Math.max(0, scrollTop);
  const safeViewport = Math.max(itemHeight, viewportHeight);
  const visibleStart = Math.floor(safeScroll / itemHeight);
  const visibleCount = Math.ceil(safeViewport / itemHeight);
  const startIndex = Math.max(0, visibleStart - overscan);
  const endIndex = Math.min(total, visibleStart + visibleCount + overscan);
  return {
    startIndex,
    endIndex,
    offsetTop: startIndex * itemHeight,
    totalHeight: total * itemHeight,
  };
}

/** Clamps a keyboard-focused list index to `[0, total - 1]` (or `-1` if empty). */
export function clampFocusIndex(index: number, total: number): number {
  if (total <= 0) return -1;
  if (index < 0) return 0;
  if (index >= total) return total - 1;
  return index;
}
