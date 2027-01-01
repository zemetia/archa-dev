import type {
  BundleSummary,
  ClipFrames,
  ExportIntent as VideoExportIntent,
  ExportOutcome,
  ExportProgress,
  JobId,
  VideoProbe,
  VideoProject,
  VideoSnapshot,
  VideoSummary,
} from '@archa/bindings';
import { getPlatform, type VideoApi } from '@archa/platform';

type VideoExportRequest = Parameters<VideoApi['exportBegin']>[0];

function toError(err: unknown, fallback: string): Error {
  if (err instanceof Error) return err;
  if (typeof err === 'string' && err.trim().length > 0) return new Error(err);
  if (typeof err === 'object' && err !== null && 'message' in err) {
    const msg = (err as { message?: unknown }).message;
    if (typeof msg === 'string' && msg.trim().length > 0) return new Error(msg);
  }
  return new Error(fallback);
}

export async function listVideos(): Promise<VideoSummary[]> {
  try {
    return await getPlatform().video.list();
  } catch (err) {
    throw toError(err, 'Failed to list video projects');
  }
}

export async function getVideo(id: string): Promise<VideoProject> {
  try {
    return await getPlatform().video.get(id);
  } catch (err) {
    throw toError(err, `Failed to load video project "${id}"`);
  }
}

export async function saveVideo(project: VideoProject): Promise<void> {
  try {
    await getPlatform().video.save(project);
  } catch (err) {
    throw toError(err, 'Failed to save video project');
  }
}

/** The project plus the revision a studio save names as its base. */
export async function getVideoSnapshot(id: string): Promise<VideoSnapshot> {
  try {
    return await getPlatform().video.snapshot(id);
  } catch (err) {
    throw toError(err, `Failed to load video project "${id}"`);
  }
}

/** Saves a studio edit made on top of `baseRevision`; resolves to the new revision. */
export async function saveVideoIf(project: VideoProject, baseRevision: string): Promise<string> {
  try {
    return await getPlatform().video.saveIf(project, baseRevision);
  } catch (err) {
    throw toError(err, 'Failed to save video project');
  }
}

/** The save was refused because the project changed on disk since the studio read it. */
export function isSaveConflict(err: unknown): boolean {
  return typeof err === 'object' && err !== null && (err as { code?: unknown }).code === 'conflict';
}

/** Asks where to save, then writes a portable `.archavideo` (project + its files). `null` when cancelled. */
export async function exportVideoBundle(
  id: string,
  suggestedName: string,
): Promise<BundleSummary | null> {
  try {
    return await getPlatform().video.exportBundle(id, suggestedName);
  } catch (err) {
    throw toError(err, 'Failed to export the video bundle');
  }
}

/** Asks for a `.archavideo` and opens it as a new project. `null` when cancelled. */
export async function importVideoBundle(): Promise<VideoProject | null> {
  try {
    return await getPlatform().video.importBundle();
  } catch (err) {
    throw toError(err, 'Failed to import the video bundle');
  }
}

export async function removeVideo(id: string): Promise<void> {
  try {
    await getPlatform().video.remove(id);
  } catch (err) {
    throw toError(err, `Failed to remove video project "${id}"`);
  }
}

export async function createVideo(name: string): Promise<VideoProject> {
  try {
    return await getPlatform().video.create(name);
  } catch (err) {
    throw toError(err, 'Failed to create video project');
  }
}

export async function renameVideo(id: string, name: string): Promise<void> {
  try {
    await getPlatform().video.rename(id, name);
  } catch (err) {
    throw toError(err, 'Failed to rename video project');
  }
}

export async function duplicateVideo(id: string): Promise<VideoProject> {
  try {
    return await getPlatform().video.duplicate(id);
  } catch (err) {
    throw toError(err, 'Failed to duplicate video project');
  }
}

/** Duration and size of a library video (needs FFmpeg). */
export async function probeVideo(assetPath: string): Promise<VideoProbe> {
  try {
    return await getPlatform().video.probe(assetPath);
  } catch (err) {
    throw toError(err, `Failed to read "${assetPath}"`);
  }
}

/** Extracts the frames of a library video for the export (cached by Rust). */
export async function extractClipFrames(
  assetPath: string,
  start: number,
  fps: number,
  count: number,
  maxSide: number,
): Promise<ClipFrames> {
  try {
    return await getPlatform().video.clipFrames(assetPath, start, fps, count, maxSide);
  } catch (err) {
    throw toError(err, `Failed to extract frames of "${assetPath}"`);
  }
}

export async function readClipFrame(key: string, index: number): Promise<ArrayBuffer> {
  try {
    return await getPlatform().video.readClipFrame(key, index);
  } catch (err) {
    throw toError(err, 'Failed to read a video frame');
  }
}

/** Bytes of any library file (pictures, SVG, video for the preview; capped at 64 MB). */
export async function readLibraryFile(path: string): Promise<ArrayBuffer> {
  try {
    return await getPlatform().assets.read(path);
  } catch (err) {
    throw toError(err, `Failed to read "${path}"`);
  }
}

export async function setActiveVideo(id: string | null): Promise<void> {
  try {
    await getPlatform().video.setActive(id);
  } catch (err) {
    throw toError(err, 'Failed to set active video project');
  }
}

export async function importVideoAsset(id: string, sourcePath: string): Promise<string> {
  try {
    return await getPlatform().video.importAsset(id, sourcePath);
  } catch (err) {
    throw toError(err, 'Failed to import video asset');
  }
}

export async function readVideoAsset(id: string, file: string): Promise<ArrayBuffer> {
  try {
    return await getPlatform().video.readAsset(id, file);
  } catch (err) {
    throw toError(err, `Failed to read video asset "${file}"`);
  }
}

export async function beginVideoExport(request: VideoExportRequest): Promise<JobId> {
  try {
    return await getPlatform().video.exportBegin(request);
  } catch (err) {
    throw toError(err, 'Failed to start video export');
  }
}

export async function pushVideoExportFrame(jobId: JobId, bytes: ArrayBuffer): Promise<void> {
  try {
    await getPlatform().video.exportFrame(jobId, bytes);
  } catch (err) {
    throw toError(err, 'Failed to write video frame');
  }
}

export async function finishVideoExport(jobId: JobId, waitedMs: number): Promise<ExportOutcome> {
  try {
    return await getPlatform().video.exportFinish(jobId, waitedMs);
  } catch (err) {
    throw toError(err, 'Failed to finalize video export');
  }
}

export function onVideoChanged(cb: (event: { id: string }) => void): () => void {
  return getPlatform().video.onChanged(cb);
}

/** Stops FFmpeg and removes the partial file; never throws (it runs on failure paths). */
export async function abortVideoExport(jobId: JobId): Promise<void> {
  await getPlatform()
    .video.exportAbort(jobId)
    .catch(() => undefined);
}

/** Cancels the running job: the next frame push is refused and the encoder is torn down. */
export async function cancelVideoExport(jobId: JobId): Promise<void> {
  await getPlatform()
    .export.cancel(jobId)
    .catch(() => undefined);
}

/** An export the agent asked for with `video_export` (one-shot). */
export async function takeAgentExport(id: string): Promise<VideoExportIntent | null> {
  try {
    return await getPlatform().video.takeExport(id);
  } catch {
    return null;
  }
}

export function onVideoExportProgress(cb: (p: ExportProgress) => void): () => void {
  return getPlatform().export.onProgress(cb);
}
