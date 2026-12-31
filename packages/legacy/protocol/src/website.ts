import { z } from 'zod';

/* ----------------------------------------------------------------------------
 * Export → Website (blueprint RENDERING/06). The core turns frames into pages (HTML + one stylesheet) and
 * lists the pictures and fonts they use; the main process copies and shrinks pictures, fetches fonts,
 * writes the folder (and a .zip next to it) in the background, with progress and an OS notification.
 * ------------------------------------------------------------------------- */

export const websiteSettingsSchema = z.object({
  /** Which frames: the selection, or every visible top-level frame. */
  pages: z.enum(['selection', 'all']).default('all'),
  /** Shrink pictures to twice their largest size on the page and re-encode opaque ones as JPEG. */
  optimizeImages: z.boolean().default(true),
  /** Download the web fonts into assets/fonts (else the page links Google Fonts). */
  localFonts: z.boolean().default(true),
  zip: z.boolean().default(true),
  /** Open index.html in the browser when the export is done. */
  openAfter: z.boolean().default(true),
});
export type WebsiteSettings = z.infer<typeof websiteSettingsSchema>;
export const DEFAULT_WEBSITE_SETTINGS: WebsiteSettings = websiteSettingsSchema.parse({});

export type WebsiteFile = { path: string; data: string };
/** A picture to copy: absolute source file (or http URL / data: URL) → path inside the site; max size it shows at. */
export type WebsiteAssetJob = { from: string; path: string; maxWidth: number; maxHeight: number };
export type WebsitePageInfo = { file: string; title: string; variants: Array<{ id: string; name: string; width: number; height: number; minWidth: number; maxWidth: number | null }> };
export type WebsiteSource = {
  files: WebsiteFile[];
  assets: WebsiteAssetJob[];
  fonts: Array<{ family: string; weights: number[] }>;
  googleCss: string | null;
  pages: WebsitePageInfo[];
  /** TAURI-PORT: the document the `asset:` pictures belong to (Rust reads them from its file). */
  docId?: string;
};

export const websiteJobSchema = z.object({
  jobId: z.string().min(1).max(100),
  /** Folder to write into (created; existing files with the same names are replaced). */
  dir: z.string().min(1).max(4096),
  settings: websiteSettingsSchema,
  source: z.object({
    files: z.array(z.object({ path: z.string().min(1).max(400), data: z.string() })).max(500),
    assets: z.array(z.object({ from: z.string().min(1).max(8_000_000), path: z.string().min(1).max(400), maxWidth: z.number(), maxHeight: z.number() })).max(5000),
    fonts: z.array(z.object({ family: z.string().max(200), weights: z.array(z.number()) })).max(50),
    googleCss: z.string().max(4000).nullable(),
    pages: z.array(z.unknown()).max(500),
    docId: z.string().optional(),
  }),
});
export type WebsiteJob = z.infer<typeof websiteJobSchema>;
export type WebsiteProgress = { jobId: string; phase: 'pages' | 'images' | 'fonts' | 'zip' | 'finish'; done: number; total: number };
export type WebsiteResult = { dir: string; index: string; zip?: string; files: number; bytes: number; savedBytes: number; ms: number };
