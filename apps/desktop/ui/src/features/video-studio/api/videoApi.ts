import type {
  ExportIntent as VideoExportIntent,
  ExportOutcome,
  ExportProgress,
  JobId,
  VideoProject,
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

export async function removeVideo(id: string): Promise<void> {
  try {
    await getPlatform().video.remove(id);
  } catch (err) {
    throw toError(err, `Failed to remove video project "${id}"`);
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
