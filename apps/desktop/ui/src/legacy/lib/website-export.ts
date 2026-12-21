import { DEFAULT_WEBSITE_SETTINGS, websiteSettingsSchema, type WebsiteResult, type WebsiteSettings, type WebsiteSource } from '@archa/protocol';
import { getPlatform } from '@archa/platform'; // TAURI-PORT:
import type { ArchaDocument } from '@archa/core';
import { pageOrder } from './geometry';
import { CANCELLED, JobQueue } from './job-queue';
import { allPages } from './pdf-export';
import { toast, useStore } from './store';

/*
 * Website export in the app (blueprint RENDERING/06): settings remembered per document, which frames
 * become pages, and background jobs. Both Export and Preview snapshot the document at the click and
 * write HTML, CSS, images, and fonts in the background; PdfJobsStack shows progress in the corner.
 */

const key = (doc: ArchaDocument) => `archa.websiteExport.${doc.meta.id}`;

/** Last website export settings used for this document, or the defaults. */
export function loadWebsiteSettings(doc: ArchaDocument): WebsiteSettings {
  try {
    const raw = localStorage.getItem(key(doc));
    const parsed = raw ? websiteSettingsSchema.safeParse({ ...DEFAULT_WEBSITE_SETTINGS, ...JSON.parse(raw) }) : null;
    return parsed?.success ? parsed.data : DEFAULT_WEBSITE_SETTINGS;
  } catch {
    return DEFAULT_WEBSITE_SETTINGS;
  }
}

export function saveWebsiteSettings(doc: ArchaDocument, s: WebsiteSettings) {
  try { localStorage.setItem(key(doc), JSON.stringify(s)); } catch { /* storage off: settings are just not remembered */ }
}

/** The node ids to export for these settings, or a message saying why there are none. */
export function websitePagesFor(doc: ArchaDocument, s: WebsiteSettings, selection: string[]): string[] | string {
  if (s.pages === 'selection') return selection.length ? pageOrder(doc, selection) : 'Select the frames to export, or pick All';
  const all = allPages(doc);
  return all.length ? all : 'No frames on the canvas';
}

/** One website export runs at a time; finished cards leave by themselves, failed ones stay for Retry. */
export const websiteJobs = new JobQueue<WebsiteResult>(1, (jobs) => useStore.setState({ websiteJobs: jobs }), (job) => {
  if (job.state === 'done' || job.state === 'cancelled') setTimeout(() => websiteJobs.dismiss(job.id), job.state === 'done' ? 8000 : 2500);
});

const siteSlug = (name: string) => name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '') || 'website';

async function fetchWebsiteSource(ids: string[]): Promise<{ source: WebsiteSource; siteName: string } | null> {
  const { client, doc, activeDocId, docs } = useStore.getState();
  if (!client || !doc || !activeDocId || !ids.length) return null;
  const siteName = docs.find((d) => d.id === activeDocId)?.name ?? doc.meta.name;
  try {
    // Snapshot the document at the click so edits during export never leak into this build.
    const source = await client.call('export.websiteSource', { docId: activeDocId, nodeIds: ids, siteName });
    return { source, siteName };
  } catch (e) {
    toast(`Export failed: ${(e as Error).message}`, 'error');
    return null;
  }
}

function queueWebsiteJob(label: string, dir: string, settings: WebsiteSettings, source: WebsiteSource) {
  const jobId = `web-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`;
  websiteJobs.add(jobId, label, async ({ progress }) => {
    const off = getPlatform().archa.onWebsiteProgress((p) => { if (p.jobId === jobId) progress(p); }); // TAURI-PORT:
    try {
      const r = await getPlatform().archa.exportWebsite({ jobId, dir, settings: { ...settings }, source }); // TAURI-PORT:
      if ('error' in r) throw new Error(r.error);
      return 'cancelled' in r ? CANCELLED : r;
    } finally {
      off();
    }
  }, () => getPlatform().archa.cancelWebsite(jobId)); // TAURI-PORT:
}

/** Snapshot now, ask for a parent folder, then build `<picked>/<slug>` in the background. */
export async function startWebsiteExport(ids: string[], s: WebsiteSettings): Promise<void> {
  const snap = await fetchWebsiteSource(ids);
  if (!snap) return;
  const picked = await getPlatform().archa.pickFolder('Export website to…'); // TAURI-PORT:
  if (!picked) return;
  useStore.setState({ lastExportedFormat: 'website' });
  const folderName = siteSlug(snap.siteName);
  const sep = picked.includes('\\') ? '\\' : '/';
  const dir = `${picked.replace(/[\\/]+$/, '')}${sep}${folderName}`;
  queueWebsiteJob(folderName, dir, s, snap.source);
}

/** Snapshot now and build a fast preview into the temp preview folder, then open in browser. */
export async function previewWebsite(ids: string[], s: WebsiteSettings): Promise<void> {
  const snap = await fetchWebsiteSource(ids);
  if (!snap) return;
  const dir = await getPlatform().archa.websitePreviewDir(snap.siteName); // TAURI-PORT:
  queueWebsiteJob('Preview', dir, { ...s, zip: false, openAfter: true, optimizeImages: false, localFonts: false }, snap.source);
}
