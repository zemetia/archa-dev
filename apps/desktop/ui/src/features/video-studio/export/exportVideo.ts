import type { ExportOutcome, VideoProject } from '@archa/bindings';
import {
  abortVideoExport,
  beginVideoExport,
  finishVideoExport,
  pushVideoExportFrame,
  readVideoAsset,
} from '../api/videoApi';
import { exportSize } from '../engine/aspect';
import { cameraAt } from '../engine/camera/index';
import { SandboxHost } from '../engine/sandbox/SandboxHost';
import { frameCount } from '../engine/timeline';
import { paramsFromShot } from '../state/playhead';
import { loadShotInto } from '../state/shotLoader';
import { scheduleFrame } from './frameSchedule';
import { OrderedQueue } from './orderedQueue';

export interface VideoExportOptions {
  project: VideoProject;
  format: 'mp4' | 'gif';
  /** Pixels of the shorter side. */
  shortSide: number;
  /** Output file chosen by the person (or the agent's `video_export`). */
  path: string;
  /** `done` of `total` frames handed to the encoder. */
  onProgress: (done: number, total: number) => void;
  /** Called once the encoder job exists, so the caller can route `export.cancel` to it. */
  onJob: (jobId: string) => void;
  signal: AbortSignal;
}

const JPEG_QUALITY = 0.95;

/** Frames waiting to be sent while the next one renders. */
const FRAMES_QUEUED = 3;

/**
 * Renders every frame in a hidden sandbox (same engine as the preview, at the export size) and pushes it to the
 * Rust encoder. Rejects with `AbortError` when cancelled; the partial file is removed either way.
 */
export async function exportVideo(opts: VideoExportOptions): Promise<ExportOutcome> {
  const { project } = opts;
  const { spec } = project;
  const size = exportSize(spec.aspect, opts.shortSide);
  if (!size) throw new Error('This ratio has no valid export size.');
  const total = frameCount(spec);
  const jobId = await beginVideoExport({
    videoId: spec.id,
    format: opts.format,
    width: size.width,
    height: size.height,
    fps: spec.fps,
    totalFrames: total,
    path: opts.path,
    frameKind: 'jpeg',
  });
  opts.onJob(jobId);
  const startedAt = performance.now();
  const host = await SandboxHost.create({
    parent: document.body,
    width: size.width,
    height: size.height,
    pixelRatio: 1,
    visible: false,
  }).catch(async (e: unknown) => {
    await abortVideoExport(jobId);
    throw e;
  });
  try {
    await renderFrames(host, opts, jobId, total);
    return await finishVideoExport(jobId, Math.round(performance.now() - startedAt));
  } catch (e) {
    await abortVideoExport(jobId);
    throw e;
  } finally {
    host.dispose();
  }
}

async function renderFrames(
  host: SandboxHost,
  opts: VideoExportOptions,
  jobId: string,
  total: number,
) {
  const { project, signal } = opts;
  const { spec } = project;
  let loadedShot = -1;
  const queue = new OrderedQueue(FRAMES_QUEUED);
  for (let n = 0; n < total; n++) {
    if (signal.aborted) throw new DOMException('Export cancelled', 'AbortError');
    const { shotIndex, localT } = scheduleFrame(spec, n);
    const shot = spec.shots[shotIndex];
    if (!shot) break;
    if (shotIndex !== loadedShot) {
      await loadShotInto(host, shot, project.scenes[shot.id] ?? '', (file) =>
        readVideoAsset(spec.id, file),
      );
      loadedShot = shotIndex;
    }
    const bytes = await host.snapshot({
      t: localT,
      pose: cameraAt(shot.camera, localT, shot.duration),
      params: paramsFromShot(shot),
      mime: 'image/jpeg',
      quality: JPEG_QUALITY,
    });
    await queue.push(() => pushVideoExportFrame(jobId, bytes));
    opts.onProgress(n + 1, total);
  }
  await queue.drain();
}
