import { DEFAULT_PDF_SETTINGS, parsePageRange, pdfSettingsSchema, type PdfSettings } from '@archa/protocol';
import { getPlatform } from '@archa/platform'; // TAURI-PORT:
import type { ArchaDocument } from '@archa/core';
import { pageOrder, pageRoot } from './geometry';
import { CANCELLED, JobQueue } from './job-queue';
import { toast, useStore } from './store';

/*
 * PDF export in the app (blueprint RENDERING/05): settings remembered per document, which layers become
 * pages, and background jobs. Rust renders from the saved/active document state, writes atomically, and
 * emits `export:progress`; up to two jobs run at once while the person keeps editing. Progress shows in
 * the bottom-right stack (PdfJobsStack); the desktop shell sends an OS notification when unfocused or >= 10s.
 */

const key = (doc: ArchaDocument) => `archa.pdfExport.${doc.meta.id}`;

/** Last settings used for this document, or the defaults (Standard). */
export function loadPdfSettings(doc: ArchaDocument): PdfSettings {
  try {
    const raw = localStorage.getItem(key(doc));
    const parsed = raw ? pdfSettingsSchema.safeParse({ ...DEFAULT_PDF_SETTINGS, ...JSON.parse(raw) }) : null;
    return parsed?.success ? parsed.data : DEFAULT_PDF_SETTINGS;
  } catch {
    return DEFAULT_PDF_SETTINGS;
  }
}

export function savePdfSettings(doc: ArchaDocument, s: PdfSettings) {
  try { localStorage.setItem(key(doc), JSON.stringify(s)); } catch { /* storage off: settings are just not remembered */ }
}

/** Every visible top-level frame of the canvas, in slide order — what "All pages" means. */
export function allPages(doc: ArchaDocument): string[] {
  return pageOrder(doc, doc.children(pageRoot(doc)).filter((n) => n.visible && n.type === 'frame').map((n) => n.id));
}

/** The node ids to print for these settings, or a message saying why there are none. */
export function pagesFor(doc: ArchaDocument, s: PdfSettings, selection: string[]): string[] | string {
  if (s.pages === 'selection') return selection.length ? pageOrder(doc, selection) : 'Select the frames to export, or pick All';
  const all = allPages(doc);
  if (!all.length) return 'No frames on the canvas';
  if (s.pages === 'all') return all;
  const picked = parsePageRange(s.range, all.length);
  return typeof picked === 'string' ? picked : picked.map((i) => all[i]!);
}

export type PdfDone = { files: string[]; bytes: number; ms: number };

/** Two exports print at once; finished cards leave by themselves, failed ones stay for Retry. */
export const pdfJobs = new JobQueue<PdfDone>(2, (jobs) => useStore.setState({ pdfJobs: jobs }), (job) => {
  if (job.state === 'done' || job.state === 'cancelled') setTimeout(() => pdfJobs.dismiss(job.id), job.state === 'done' ? 8000 : 2500);
});

/** Snapshot now, ask where to save, then queue. Returns once the job is queued (or nothing happens). */
export async function startPdfExport(ids: string[], s: PdfSettings): Promise<void> {
  const { client, doc, activeDocId, docs } = useStore.getState();
  if (!client || !doc || !activeDocId || !ids.length) return;
  const docName = docs.find((d) => d.id === activeDocId)?.name ?? 'Pages';
  const name = ids.length === 1 ? doc.require(ids[0]!).name : docName;
  let src: { html: string; pages: Array<{ name: string; width: number; height: number }> };
  try {
    // The document as it is at the click: later edits do not reach this export.
    src = await client.call('export.pdfSource', { docId: activeDocId, nodeIds: ids });
  } catch (e) {
    toast(`Export failed: ${(e as Error).message}`, 'error');
    return;
  }
  // The boxes as laid out now (text sizes, auto-layout), so the PDF matches the canvas.
  const geometry = geometryOf(doc, ids);
  const path = await getPlatform().archa.showExportDialog(`${name}.pdf`, 'pdf'); // TAURI-PORT:
  if (!path) return;
  useStore.setState({ lastExportedFormat: 'pdf' });
  const settings = { ...s };
  const file = path.slice(Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/')) + 1);
  const jobId = `pdf-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`;
  pdfJobs.add(jobId, file, async ({ progress }) => {
    const off = getPlatform().archa.onPdfProgress((p) => { if (p.jobId === jobId) progress(p); }); // TAURI-PORT:
    try {
      const r = await getPlatform().archa.exportPdf({ jobId, docId: activeDocId, nodeIds: ids, html: src.html, pages: src.pages, path, title: docName, settings, geometry }); // TAURI-PORT:
      if ('error' in r) throw new Error(r.error);
      return 'cancelled' in r ? CANCELLED : r;
    } finally {
      off();
    }
  }, () => getPlatform().archa.cancelPdf(jobId)); // TAURI-PORT:
}

/** Menu / right-click "Export as PDF": the layers given, with this document's last settings. */
export function quickPdfExport(nodeIds: string[]) {
  const { doc } = useStore.getState();
  if (!doc) return;
  const ids = nodeIds.length ? pageOrder(doc, nodeIds) : allPages(doc);
  if (!ids.length) { toast('No frames to export', 'error'); return; }
  void startPdfExport(ids, loadPdfSettings(doc));
}

/** Position and size of every node under `ids`, as the renderer measured them. */
function geometryOf(doc: ArchaDocument, ids: string[]): Array<{ id: string; x: number; y: number; width: number; height: number }> {
  const out: Array<{ id: string; x: number; y: number; width: number; height: number }> = [];
  const walk = (id: string) => {
    const n = doc.get(id);
    if (!n) return;
    out.push({ id, x: n.x, y: n.y, width: n.width, height: n.height });
    for (const c of doc.children(id)) walk(c.id);
  };
  ids.forEach(walk);
  return out;
}
