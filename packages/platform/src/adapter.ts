import type {
  AgentRunRequest,
  BrowserStatus,
  ChromaKeyRequest,
  ChromaKeyResponse,
  Document,
  DocumentState,
  DocumentSummary,
  ExportDocumentRequest,
  ExportOutcome,
  ExportProgress,
  ExportWebsiteRequest,
  Id,
  ImportCaptureOutcome,
  ImportCaptureRequest,
  JobId,
  OpenedDocument,
  PluginDownloadProgress,
  PluginStatus,
  ProcessImageRequest,
  ProcessImageResponse,
  RemoveBackgroundRequest,
  RemoveBackgroundResult,
  UpdateStatus,
  AssetEntry,
  ClipFrames,
  BundleSummary,
  VideoProbe,
  AssetQuery,
  AssetUse,
  FolderNode,
  VideoProject,
  VideoSnapshot,
  VideoSummary,
  WebsiteWriteOutcome,
  ExportIntent as VideoExportIntent,
  ExportRequest as VideoExportRequest,
} from '@archa/bindings';

import type { ArchaBridge } from './legacy/bridge';

export type Unsubscribe = () => void;
export type PlatformKind = 'electron' | 'tauri' | 'web';

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface AppliedOps {
  docId: Id;
  revision: number;
  ops: unknown[];
  touched: string[];
  dirty: boolean;
}

export interface DocumentChangedPayload {
  id: Id;
  revision?: number;
  ops?: unknown[];
  touched?: string[];
  dirty?: boolean;
  /** Id of the agent run that made the change (MCP calls carry it), when known. */
  origin?: string;
}

/** Document CRUD. Electron: core RPC over MessagePort. Tauri: `archa-api` commands. */
export interface DocumentsApi {
  list(): Promise<DocumentSummary[]>;
  create(title: string): Promise<Document>;
  get(id: Id): Promise<Document>;
  delete(id: Id): Promise<boolean>;
  open(reference: string): Promise<OpenedDocument>;
  save(doc?: string, path?: string): Promise<DocumentSummary>;
  getState(doc?: string): Promise<DocumentState>;
  listProjectFiles(folder: string): Promise<DocumentSummary[]>;
  readAsset(doc: Id, src: string): Promise<ArrayBuffer>;
  applyOps(doc: Id, ops: unknown[]): Promise<AppliedOps>;
  undo(doc: Id): Promise<AppliedOps | null>;
  redo(doc: Id): Promise<AppliedOps | null>;
  rename(doc: Id, name: string): Promise<DocumentSummary>;
  /** Fires after any document was created, opened, saved, mutated or deleted (Tauri: the `document:changed` event). */
  onChanged(cb: (id: Id, delta?: DocumentChangedPayload) => void): Unsubscribe;
}

/** Dialogs and OS shell actions. */
export interface FilesApi {
  openDialog(): Promise<string | null>;
  saveDialog(suggestedName: string): Promise<string | null>;
  pickFolder(title: string): Promise<string | null>;
  openPath(path: string): Promise<string>;
  showInFolder(path: string): Promise<void>;
}

export interface PdfExportArgs {
  jobId: string;
  html: string;
  pages: Array<{ name: string; width: number; height: number }>;
  path: string;
  title?: string;
}

export type PdfExportResult =
  { files: string[]; bytes: number; ms: number } | { cancelled: true } | { error: string };

export interface PdfProgress {
  jobId: string;
  phase: 'load' | 'images' | 'page' | 'finish';
  done: number;
  total: number;
}

export interface ExportApi {
  /** Transition API: Electron prints HTML through Chromium. Removed when `document` is real on both. */
  pdf(args: PdfExportArgs): Promise<PdfExportResult>;
  cancelPdf(jobId: string): void;
  onPdfProgress(cb: (p: PdfProgress) => void): Unsubscribe;
  /**
   * Rust export pipeline (`archa-export`). The caller picks `path` (`files.saveDialog`) and `job_id`; Rust writes the
   * file and answers with its path and size. No file content crosses the IPC. Rejects with code `cancelled` after `cancel`.
   */
  document(request: ExportDocumentRequest): Promise<ExportOutcome>;
  /** Exports frames as a static responsive website directory (and optional `.zip`). */
  website(request: ExportWebsiteRequest): Promise<WebsiteWriteOutcome>;
  /** Stops a running `document(...)` job; resolves to whether it was running. */
  cancel(jobId: JobId): Promise<boolean>;
  /** Progress of every running `document(...)` job (Tauri: the `export:progress` event; each report has `job_id`). */
  onProgress(cb: (p: ExportProgress) => void): Unsubscribe;
}

/** Video AI (beta). Projects live in Rust; the webview renders frames and pushes them to the encoder. */
export interface VideoApi {
  list(): Promise<VideoSummary[]>;
  get(id: string): Promise<VideoProject>;
  /** Validates and stores the project (spec + scene code). Rejects with the list of problems. */
  save(project: VideoProject): Promise<void>;
  /** The project plus the revision a studio save names as its base. */
  snapshot(id: string): Promise<VideoSnapshot>;
  /** Saves only if the stored project is still at `baseRevision`; resolves to the new revision.
   * Rejects with code `conflict` when the agent (or a relink) saved in between. */
  saveIf(project: VideoProject, baseRevision: string): Promise<string>;
  remove(id: string): Promise<void>;
  /** A new project (9:16, one black 5 s scene); returns it. */
  create(name: string): Promise<VideoProject>;
  rename(id: string, name: string): Promise<void>;
  /** Copies a project under a new id ("<name> copy"); returns the copy. */
  duplicate(id: string): Promise<VideoProject>;
  /** Extracts `count` frames of a library video at `fps` from `start` seconds (FFmpeg, cached). */
  clipFrames(
    assetPath: string,
    start: number,
    fps: number,
    count: number,
    maxSide: number,
  ): Promise<ClipFrames>;
  /** Duration and size of a library video (FFmpeg). */
  probe(assetPath: string): Promise<VideoProbe>;
  /** Asks where to save, then writes a portable `.archavideo` (project + the files it uses). `null` when cancelled. */
  exportBundle(id: string, suggestedName: string): Promise<BundleSummary | null>;
  /** Asks for a `.archavideo` and opens it as a new project. `null` when cancelled. */
  importBundle(): Promise<VideoProject | null>;
  /** One frame (JPEG) of a set made by `clipFrames`. */
  readClipFrame(key: string, index: number): Promise<ArrayBuffer>;
  /** The project the agent's `video_*` tools use when they get no id. `null` when the studio closes. */
  setActive(id: string | null): Promise<void>;
  /** Copies a picture into the video cache dir and returns the file name to use in `AssetRef.file`. */
  importAsset(id: string, sourcePath: string): Promise<string>;
  /** Bytes of a cached picture, for the sandbox (which has no file access). */
  readAsset(id: string, file: string): Promise<ArrayBuffer>;
  /** Starts FFmpeg for one export. Returns the job id (also used with `export.cancel` and `export.onProgress`). */
  exportBegin(request: VideoExportRequest): Promise<JobId>;
  /** Pushes frame `n` (JPEG or PNG bytes, in order). Progress arrives through `export.onProgress`. */
  exportFrame(jobId: JobId, bytes: ArrayBuffer): Promise<void>;
  /** Closes FFmpeg, writes the file and notifies the OS when appropriate. */
  exportFinish(jobId: JobId, waitedMs?: number): Promise<ExportOutcome>;
  /** Stops FFmpeg and removes the partial file (cancel or a failed render). */
  exportAbort(jobId: JobId): Promise<void>;
  /** An export the agent asked for with `video_export`; one-shot. */
  takeExport(id: string): Promise<VideoExportIntent | null>;
  /** The agent changed a video (`video_create` / `video_update` / `video_export`); reload it. */
  onChanged(cb: (e: { id: string }) => void): Unsubscribe;
}

export interface BrowserApi {
  /** Where the native browser view should sit; `null` hides it. */
  setBounds(rect: Rect | null): void;
  /** Loads `url` in the browser view and resolves when the page has loaded. */
  navigate(url: string): Promise<void>;
  /** PNG of the browser view as a `data:` URL (used to show a still while an overlay covers the native view). */
  snapshot(): Promise<string>;
  /** Shape differs per platform until the browser port (porting-order row 8). */
  getState(): Promise<BrowserStatus | unknown>;
  ui(action: string, arg?: string): Promise<string | null>;
  /** Captures an `http(s)` web page from the in-app browser, sanitizes HTML, and inserts canvas layers. */
  importCapture(request: ImportCaptureRequest): Promise<ImportCaptureOutcome>;
  onState(cb: (state: unknown) => void): Unsubscribe;
}

export interface NotificationsApi {
  notify(title: string, body: string): Promise<void>;
}

export interface UpdaterApi {
  check(): Promise<UpdateStatus>;
}

export interface IpcStatus {
  listening: boolean;
  connectedAgents: number;
}

export interface AgentApi {
  run(request: AgentRunRequest): Promise<string>;
  runCli(config: unknown): Promise<unknown>;
  /** Stops one agent run (its whole process tree). Resolves `false` when it was not running. */
  stopRun(runId: string): Promise<boolean>;
  onEvent(cb: (event: unknown) => void): Unsubscribe;
  getIpcStatus(): Promise<IpcStatus>;
  onChanged(cb: (connectedAgents: number) => void): Unsubscribe;
  providersOverview(): Promise<unknown>;
  providersSetKey(provider: string, key: string | null): Promise<unknown>;
  providersSelect(
    capability: string,
    provider: string | null,
    model: string | null,
  ): Promise<unknown>;
  providersModels(provider: string, capability: string, refresh?: boolean): Promise<unknown>;
  providersTest(
    provider: string,
    key?: string,
    capability?: string,
    model?: string,
  ): Promise<unknown>;
  aiComplete(request: unknown): Promise<unknown>;
  aiGenerateImage(request: unknown): Promise<unknown>;
  aiDecide(request: unknown): Promise<unknown>;
  /** Locates agent CLIs without running them (instant; carries version/error only if already probed). */
  listAdapters(): Promise<unknown>;
  /** Locates and runs `--version` on each CLI. Slow (seconds); never await it on a boot path. */
  probeAdapters(): Promise<unknown>;
  /** Models, effort levels and minimum CLI versions of one agent CLI (cached in Rust; `refresh` asks the CLI again). */
  listModels(agentId: string, refresh?: boolean): Promise<unknown>;
  chatList(docId: string): Promise<unknown>;
  chatAppend(docId: string, message: unknown): Promise<void>;
  chatDeleteThread(docId: string, threadId: string): Promise<void>;
  memoryList(scope?: string): Promise<unknown>;
  memoryRemember(key: string, text: string, scope?: string): Promise<unknown>;
  memoryForget(key: string): Promise<boolean>;
  memoryRecall(query?: string, scope?: string): Promise<unknown>;
  orchestraDelegate(request: unknown): Promise<unknown>;
  orchestraTell(worker: string, message: string): Promise<unknown>;
  orchestraWait(workers?: string[]): Promise<unknown>;
  orchestraList(parentThreadId?: string): Promise<unknown>;
  skillsList(docId?: string): Promise<unknown>;
  skillsRead(id: string): Promise<{ content: string }>;
  readSkill(name: string, file?: string): Promise<{ text: string }>;
  accountsOverview(): Promise<unknown>;
  accountsCreate(request: unknown): Promise<unknown>;
  accountsUpdate(request: unknown): Promise<unknown>;
  accountsDelete(id: string): Promise<void>;
  accountsCaptureHost(): Promise<unknown>;
  accountsUseOnHost(id: string): Promise<void>;
  accountsLoginStart(id: string, email?: string): Promise<unknown>;
  accountsLoginCode(id: string, code: string): Promise<unknown>;
  accountsLoginCancel(id: string): Promise<void>;
  openExternalUrl(url: string): Promise<void>;
}

/** Frameless window controls (used by the custom title bar). */
export interface WindowApi {
  minimize(): Promise<void>;
  toggleMaximize(): Promise<void>;
  close(): Promise<void>;
  isMaximized(): Promise<boolean>;
  startDragging(): Promise<void>;
  onResized(cb: () => void): Unsubscribe;
  /** Zoom/pinch settings the web view really applies (gesture diagnostics). */
  zoomSettings(): Promise<WebviewZoomSettings>;
  /** Changes zoom/pinch handling of the web view at run time (diagnostics A/B switch). */
  setZoomOptions(options: WebviewZoomOptions): Promise<void>;
}

/** What WebView2 reports for the settings that decide pinch/zoom behaviour; `null` = not exposed. */
export interface WebviewZoomSettings {
  isZoomControlEnabled: boolean | null;
  isPinchZoomEnabled: boolean | null;
  isSwipeNavigationEnabled: boolean | null;
  areBrowserAcceleratorKeysEnabled: boolean | null;
  zoomFactor: number | null;
  additionalBrowserArguments: string | null;
  /** Precision-touchpad devices Windows reports (`vid:pid`). */
  precisionTouchpads: string[];
  otherPointingDevices: string[];
}

export interface WebviewZoomOptions {
  zoomControl?: boolean;
  pinchZoom?: boolean;
}

/** Official plugin registry, resumable installer, and sidecar invocations. */
export interface PluginsApi {
  list(): Promise<PluginStatus[]>;
  install(pluginId: string, includeOptional: boolean): Promise<PluginStatus>;
  uninstall(pluginId: string): Promise<boolean>;
  removeBackground(request: RemoveBackgroundRequest): Promise<RemoveBackgroundResult>;
  onProgress(cb: (progress: PluginDownloadProgress) => void): Unsubscribe;
}

/** Pure Rust image processing (`archa-imaging`): chroma key, crop, flip, filters, resize, compress. */
export interface ImagingApi {
  chromaKey(request: ChromaKeyRequest): Promise<ChromaKeyResponse>;
  process(request: ProcessImageRequest): Promise<ProcessImageResponse>;
}

/** Built-in design, SVG, and database glossary (`archa-glossary`). */
export type GlossaryDomain = 'design' | 'database';

export interface GlossarySummary {
  id: string;
  term: string;
  short: string;
  domain: GlossaryDomain;
  category: string;
}

export interface GlossaryEntry {
  id: string;
  term: string;
  aliases: string[];
  domain: GlossaryDomain;
  category: string;
  subcategory: string;
  short: string;
  definition: string;
  prompt_snippet: string;
  avoid: string;
  related: string[];
  tags: string[];
  sources: string[];
  confidence?: string;
}

export interface GlossaryCategoryCount {
  domain: GlossaryDomain;
  category: string;
  count: number;
}

export interface GlossaryListResult {
  total: number;
  categories: GlossaryCategoryCount[];
}

export interface GlossaryApi {
  search(
    query: string,
    domain?: GlossaryDomain,
    category?: string,
    limit?: number,
  ): Promise<GlossarySummary[]>;
  get(ids: string[]): Promise<GlossaryEntry[]>;
  list(domain?: GlossaryDomain): Promise<GlossaryListResult>;
}

/** The only door from UI code to the system. Features import this, never `window.archa` or `@tauri-apps/*`. */
/** The asset library (`<data dir>/assets`). Paths are library-relative with `/`; Rust checks every one. */
export interface AssetsApi {
  tree(): Promise<FolderNode>;
  /** A folder listing, or a search when `query.text` is set. */
  query(query: AssetQuery): Promise<AssetEntry[]>;
  mkdir(path: string): Promise<void>;
  /** Returns the new path. */
  rename(path: string, newName: string): Promise<string>;
  /** Returns the new path. */
  move(path: string, destFolder: string): Promise<string>;
  /** Deletes a file or folder; resolves to how many indexed files went. */
  remove(path: string): Promise<number>;
  /** Video projects that use this file or folder. */
  usage(path: string): Promise<AssetUse[]>;
  /** Copies a file from the computer into the library (`folder` optional). */
  importFile(sourcePath: string, folder?: string): Promise<AssetEntry>;
  /** File bytes for previews (capped at 64 MB). */
  read(path: string): Promise<ArrayBuffer>;
  /** JPEG thumbnail of an image; rejects for other kinds. */
  thumbnail(path: string): Promise<ArrayBuffer>;
  /** Absolute path, for "show in folder" and "copy path". */
  absPath(path: string): Promise<string>;
  /** Native multi-file picker; `[]` when cancelled. */
  pickFiles(): Promise<string[]>;
  /** Files dropped on the window (absolute paths). */
  onFilesDropped(cb: (paths: string[]) => void): Unsubscribe;
}

export interface PlatformAdapter {
  readonly kind: PlatformKind;
  // TAURI-PORT: legacy Electron preload shape (stubbed in Tauri/web until each stage lands).
  readonly archa: ArchaBridge;
  documents: DocumentsApi;
  files: FilesApi;
  export: ExportApi;
  video: VideoApi;
  assets: AssetsApi;
  imaging: ImagingApi;
  glossary: GlossaryApi;
  plugins: PluginsApi;
  browser: BrowserApi;
  notifications: NotificationsApi;
  updater: UpdaterApi;
  agent: AgentApi;
  window: WindowApi;
}
