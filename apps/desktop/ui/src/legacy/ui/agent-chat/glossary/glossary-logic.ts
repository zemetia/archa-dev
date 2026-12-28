import type { GlossaryEntry, GlossarySummary } from '@archa/platform';

export type GlossaryExpandMode = 'compact' | 'full';

/** Badge label displayed inline in the chat composer. */
export function formatGlossaryBadgeLabel(
  entry: Pick<GlossaryEntry | GlossarySummary, 'term'>,
): string {
  return entry.term.trim();
}

/** Heading of the block appended to a sent message; the agent prompt refers to it. */
export const GLOSSARY_BLOCK_HEADING = 'Glossary terms:';

/**
 * Expands one glossary entry into model-ready text.
 * - `compact` (default): term + definition + prompt_snippet (the usage example)
 * - `full`: adds avoid guidance, aliases, and tags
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

/** Inline text a glossary badge leaves in the sentence; the details go to the block. */
export const formatGlossaryInlineRef = (label: string): string => `[${label}]`;

/**
 * Builds the block appended after the message text: one expansion per distinct entry in
 * first-seen order. An entry picked twice is expanded once, `full` winning over `compact`.
 * Returns `''` when there are no entries.
 */
export function formatGlossaryBlock(
  items: readonly { entry: GlossaryEntry; expandMode: GlossaryExpandMode }[],
): string {
  const byId = new Map<string, { entry: GlossaryEntry; mode: GlossaryExpandMode }>();
  for (const { entry, expandMode } of items) {
    const prev = byId.get(entry.id);
    byId.set(entry.id, { entry, mode: prev?.mode === 'full' ? 'full' : expandMode });
  }
  if (byId.size === 0) return '';
  const expansions = [...byId.values()].map(({ entry, mode }) =>
    formatGlossaryExpansion(entry, mode),
  );
  return [GLOSSARY_BLOCK_HEADING, ...expansions].join('\n\n');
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

/** What a key press inside the glossary dialog should do. */
export type GlossaryKeyAction = 'close' | 'next' | 'prev' | 'first' | 'last' | 'toggle' | null;

/**
 * Maps a key press to a dialog action. `inSearch`: focus is in the search field;
 * `inList`: focus is on the result list. Keys elsewhere (buttons, chips) keep their native
 * behaviour, so Enter/Space on "Sisipkan" activates that button instead of toggling a card.
 */
export function glossaryKeyAction(
  key: string,
  where: { inSearch: boolean; inList: boolean },
): GlossaryKeyAction {
  if (key === 'Escape') return 'close';
  if (!where.inSearch && !where.inList) return null;
  if (key === 'ArrowDown') return 'next';
  if (key === 'ArrowUp') return 'prev';
  if (key === 'Enter') return 'toggle';
  // In the search field these keys edit text.
  if (where.inSearch) return null;
  if (key === ' ') return 'toggle';
  if (key === 'Home') return 'first';
  if (key === 'End') return 'last';
  return null;
}

/**
 * Focus trap for Tab: the index to move focus to, or `null` to let the browser move it.
 * `current` is the index of the focused element among `count` focusables (-1 if none).
 */
export function trapTabIndex(current: number, count: number, shift: boolean): number | null {
  if (count <= 0) return null;
  if (current < 0) return shift ? count - 1 : 0;
  if (shift && current === 0) return count - 1;
  if (!shift && current === count - 1) return 0;
  return null;
}
