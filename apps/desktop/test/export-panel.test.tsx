import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { applyOps, ArchaDocument, insertOpsFor } from '@archa/core';
import { openExportPanel, select, setExportExpanded, useStore } from '../src/renderer/lib/store';
import { DesignPanel } from '../src/renderer/ui/RightPanel';
import { PdfExportPanel } from '../src/renderer/ui/inspector/PdfExportPanel';

/* Inspector Export section visibility, placement, defaults, and File > Export flow. */

const html = (el: Parameters<typeof renderToStaticMarkup>[0]) => {
  // React 19 SSR reads Zustand's initialState via getInitialState(); sync it with the latest store state for the test render.
  Object.assign(useStore.getInitialState(), useStore.getState());
  return renderToStaticMarkup(el).replace(/<!-- -->/g, '');
};

function makeDoc() {
  const doc = ArchaDocument.create('Deck');
  const root = doc.pages[0]!.rootId;
  const f1 = insertOpsFor({ type: 'frame', name: 'Page 1', x: 0, y: 0, width: 800, height: 600 } as never, root);
  applyOps(doc, f1.ops);
  const f2 = insertOpsFor({ type: 'frame', name: 'Page 2', x: 900, y: 0, width: 800, height: 600 } as never, root);
  applyOps(doc, f2.ops);
  const rect = insertOpsFor({ type: 'rect', name: 'Card', x: 40, y: 40, width: 200, height: 120 } as never, f1.rootId);
  applyOps(doc, rect.ops);
  return { doc, frame1: f1.rootId, frame2: f2.rootId, rect: rect.rootId };
}

function resetStore(doc: ArchaDocument | null, selection: string[] = []) {
  useStore.setState({
    doc,
    activeDocId: doc?.meta.id ?? null,
    docs: doc ? [{ id: doc.meta.id, name: doc.meta.name, project: null, filePath: null, dirty: false, revision: doc.revision }] : [],
    selection,
    rev: 1,
    tool: 'select',
    rightOpen: true,
    exportExpanded: false,
    documentExportOpen: false,
    lastExportedFormat: null,
    exportKindOverride: null,
    exportScopeOverride: null,
    exportRequestSeq: 0,
  });
}

describe('Inspector Export section', () => {
  beforeEach(() => resetStore(null));
  afterEach(() => resetStore(null));

  it('hides Export and shows Document + Shortcuts when nothing is selected (idle)', () => {
    const { doc } = makeDoc();
    resetStore(doc, []);
    const out = html(createElement(DesignPanel));
    expect(out).toContain('Document');
    expect(out).toContain('Shortcuts');
    expect(out).not.toContain('aria-label="PDF quality"');
    expect(out).not.toContain('Select the frames to export');
    expect(out).not.toContain('text-danger');
    expect(out).not.toContain('aria-expanded');
  });

  it('shows Export collapsed at the bottom when a frame is selected, and expands to PDF with Selected scope', () => {
    const { doc, frame1 } = makeDoc();
    resetStore(doc, [frame1]);

    const collapsed = html(createElement(DesignPanel));
    expect(collapsed).toContain('Export');
    expect(collapsed).toContain('aria-expanded="false"');
    expect(collapsed).not.toContain('aria-label="PDF quality"');
    expect(collapsed.indexOf('Code')).toBeGreaterThan(-1);
    expect(collapsed.indexOf('Export')).toBeGreaterThan(collapsed.indexOf('Code'));

    setExportExpanded(true);
    const expanded = html(createElement(DesignPanel));
    expect(expanded).toContain('aria-expanded="true"');
    expect(expanded).toContain('aria-label="PDF quality"');
    expect(expanded).toContain('Selected · 1');
    expect(expanded).toContain('1 page');
    expect(expanded).toContain('One PDF');
    expect(expanded).toContain('Advanced');
    expect(expanded).toContain('Export PDF');
    expect(expanded).not.toContain('text-danger');
  });

  it('shows Export collapsed for non-frame layers and defaults to PNG before any export', () => {
    const { doc, rect } = makeDoc();
    resetStore(doc, [rect]);

    const collapsed = html(createElement(DesignPanel));
    expect(collapsed).toContain('Export');
    expect(collapsed).toContain('aria-expanded="false"');

    setExportExpanded(true);
    const expanded = html(createElement(DesignPanel));
    expect(expanded).toContain('aria-expanded="true"');
    expect(expanded).toContain('Export PNG');
    expect(expanded).not.toContain('aria-label="PDF quality"');
  });

  it('shows Export collapsed at the bottom for multi-selection and defaults to PDF when frames are included', () => {
    const { doc, frame1, frame2 } = makeDoc();
    resetStore(doc, [frame1, frame2]);

    const collapsed = html(createElement(DesignPanel));
    expect(collapsed).toContain('2 layers');
    expect(collapsed).toContain('aria-expanded="false"');
    expect(collapsed.indexOf('Export')).toBeGreaterThan(collapsed.indexOf('Arrange'));

    setExportExpanded(true);
    const expanded = html(createElement(DesignPanel));
    expect(expanded).toContain('aria-label="PDF quality"');
    expect(expanded).toContain('Selected · 2');
    expect(expanded).toContain('2 pages');
  });

  it('remembers collapsed/expanded state across selections and uses last exported format', () => {
    const { doc, frame1, frame2 } = makeDoc();
    resetStore(doc, [frame1]);
    setExportExpanded(true);

    select([frame2]);
    expect(useStore.getState().exportExpanded).toBe(true);
    let out = html(createElement(DesignPanel));
    expect(out).toContain('aria-expanded="true"');

    useStore.setState({ lastExportedFormat: 'svg' });
    out = html(createElement(DesignPanel));
    expect(out).toContain('Export SVG');

    setExportExpanded(false);
    select([frame1]);
    expect(useStore.getState().exportExpanded).toBe(false);
    expect(html(createElement(DesignPanel))).toContain('aria-expanded="false"');
  });

  it('opens Export inline with PDF and scope=All via File > Export / Ctrl+Shift+E even with no selection', () => {
    const { doc, frame1 } = makeDoc();
    resetStore(doc, []);

    openExportPanel();
    const st = useStore.getState();
    expect(st.rightOpen).toBe(true);
    expect(st.documentExportOpen).toBe(true);
    expect(st.exportExpanded).toBe(true);

    const out = html(createElement(DesignPanel));
    expect(out).toContain('Export');
    expect(out).toContain('aria-label="PDF quality"');
    expect(out).toContain('2 pages');
    expect(out).toContain('Export PDF · 2 pages');
    expect(out).not.toContain('text-danger');

    // Selecting a layer clears documentExportOpen so deselecting returns to clean idle.
    select([frame1]);
    expect(useStore.getState().documentExportOpen).toBe(false);
    select([]);
    expect(html(createElement(DesignPanel))).not.toContain('aria-label="PDF quality"');
  });

  it('never renders a red error in resting state when selection is empty or canvas has no frames', () => {
    const emptyDoc = ArchaDocument.create('Empty');
    resetStore(emptyDoc, []);
    openExportPanel();

    const emptyOut = html(createElement(DesignPanel));
    expect(emptyOut).toContain('No frames on the canvas');
    expect(emptyOut).not.toContain('text-danger');

    const { doc } = makeDoc();
    resetStore(doc, []);
    const directPanel = html(createElement(PdfExportPanel, { ids: [] }));
    expect(directPanel).toContain('2 pages');
    expect(directPanel).not.toContain('Select the frames to export');
    expect(directPanel).not.toContain('text-danger');
  });
});
