import type { ExportOutcome, VideoProject } from '@archa/bindings';
import {
  abortVideoExport,
  beginVideoExport,
  finishVideoExport,
  pushVideoExportFrame,
  readVideoAsset,
} from '../api/videoApi';
import { exportSize } from '../engine/aspect';
import { planAudio } from '../engine/audio';
import { cameraAt } from '../engine/camera/index';
import { totalFrames } from '../engine/clips/index';
import { planFrame, type Size } from '../engine/compose/index';
import { SandboxHost } from '../engine/sandbox/SandboxHost';
import { paramsFromShot } from '../state/playhead';
import { loadShotInto } from '../state/shotLoader';
import { compositeFrame } from './compositeFrame';
import { LayerAssets } from './layerAssets';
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
 * Renders every frame in a hidden sandbox (same engine as the preview, at the export size),
 * composites overlay layers with the shared drawing module, and pushes each frame to the
 * Rust encoder. Rejects with `AbortError` when cancelled; the partial file is removed either way.
 */
export async function exportVideo(opts: VideoExportOptions): Promise<ExportOutcome> {
  const { project } = opts;
  const { spec } = project;
  const size = exportSize(spec.aspect, opts.shortSide);
  if (!size) throw new Error('This ratio has no valid export size.');
  const total = totalFrames(spec);
  const jobId = await beginVideoExport({
    videoId: spec.id,
    format: opts.format,
    width: size.width,
    height: size.height,
    fps: spec.fps,
    totalFrames: total,
    path: opts.path,
    frameKind: 'jpeg',
    audio: opts.format === 'mp4' ? planAudio(spec) : [],
  });
  opts.onJob(jobId);
  const startedAt = performance.now();
  const assets = new LayerAssets();
  let host: SandboxHost | null = null;
  try {
    await assets.prepare(spec, size);
    host = await SandboxHost.create({
      parent: document.body,
      width: size.width,
      height: size.height,
      pixelRatio: 1,
      visible: false,
    });
    await renderFrames(host, opts, size, assets, jobId, total);
    return await finishVideoExport(jobId, Math.round(performance.now() - startedAt));
  } catch (e) {
    await abortVideoExport(jobId);
    throw e;
  } finally {
    host?.dispose();
    assets.dispose();
  }
}

async function renderFrames(
  host: SandboxHost,
  opts: VideoExportOptions,
  size: Size,
  assets: LayerAssets,
  jobId: string,
  total: number,
) {
  const { project, signal } = opts;
  const { spec } = project;
  let loadedShotId: string | null = null;
  const queue = new OrderedQueue(FRAMES_QUEUED);

  for (let n = 0; n < total; n += 1) {
    if (signal.aborted) throw new DOMException('Export cancelled', 'AbortError');
    const t = n / spec.fps;
    const plan = planFrame(spec, t);
    const sceneJpegs: ArrayBuffer[] = [];

    for (const layer of plan.scenes) {
      const shot = spec.shots.find((s) => s.id === layer.clip.shotId);
      if (!shot) continue;
      if (shot.id !== loadedShotId) {
        await loadShotInto(host, shot, project.scenes[shot.id] ?? '', (file) =>
          readVideoAsset(spec.id, file),
        );
        loadedShotId = shot.id;
      }
      sceneJpegs.push(
        await host.snapshot({
          t: layer.sourceT,
          pose: cameraAt(shot.camera, layer.sourceT, shot.duration),
          params: { ...paramsFromShot(shot), ...layer.params },
          mime: 'image/jpeg',
          quality: JPEG_QUALITY,
        }),
      );
    }

    const bytes = await compositeFrame(size, spec.fps, plan, sceneJpegs, assets);
    await queue.push(() => pushVideoExportFrame(jobId, bytes));
    opts.onProgress(n + 1, total);
  }
  await queue.drain();
}
