import type { ArchaDocument } from '@archa/core';

/**
 * Bookkeeping for drag previews: gestures edit the view model and repaint without a revision bump,
 * so something has to remember that the mirror is ahead of the core until the gesture ends.
 */
export class PreviewTracker {
  private dirty = false;
  private connectors: { doc: ArchaDocument; revision: number; size: number; ids: string[] } | null = null;

  /** The mirror was edited without a revision bump. */
  mark() {
    this.dirty = true;
  }

  get isDirty() {
    return this.dirty;
  }

  /** Reads and clears the flag in one step, so a gesture that starts while a release is still committing keeps its own flag. */
  take(): boolean {
    const was = this.dirty;
    this.dirty = false;
    return was;
  }

  /**
   * Top-level nodes (children of the page root) whose cached bitmaps a preview edit of `touched` made stale:
   * the owners of the touched layers and of every connector (routing may have moved any of them).
   */
  staleTopLevels(d: ArchaDocument, root: string, touched: readonly string[]): Set<string> {
    const stale = new Set<string>();
    const top = (id: string) => {
      let n = d.get(id);
      while (n?.parentId && n.parentId !== root) n = d.get(n.parentId);
      if (n) stale.add(n.id);
    };
    for (const id of touched) top(id);
    for (const id of this.connectorIds(d)) top(id);
    return stale;
  }

  /** Connector ids, rescanned only when the document, its revision or its size changed (a preview never adds or removes nodes). */
  private connectorIds(d: ArchaDocument): string[] {
    const c = this.connectors;
    if (c && c.doc === d && c.revision === d.revision && c.size === d.nodes.size) return c.ids;
    const ids: string[] = [];
    for (const n of d.nodes.values()) if (n.type === 'connector') ids.push(n.id);
    this.connectors = { doc: d, revision: d.revision, size: d.nodes.size, ids };
    return ids;
  }
}

/**
 * A gesture ended without a release (pointer cancelled, capture lost, Esc): nothing is committed, so a
 * mirror that was edited by the preview is reloaded from the core instead of staying mutated.
 */
export function abandonPreview(p: PreviewTracker, hooks: { invalidateAll: () => void; resync: () => void; redraw: () => void }) {
  if (p.take()) {
    hooks.invalidateAll();
    hooks.resync();
  } else hooks.redraw();
}
