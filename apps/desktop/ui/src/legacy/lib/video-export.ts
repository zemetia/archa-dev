import { getPlatform } from '@archa/platform'; // TAURI-PORT:
import { cancelVideoExport, exportVideo, getVideo, onVideoExportProgress, type VideoExportOptions } from '../../features/video-studio';
import type { VideoProject } from '@archa/bindings';
import { CANCELLED, JobQueue } from './job-queue';
import { toast, useStore } from './store';

/*
 * Video exports in the app: the same background job queue and corner cards as PDF and website exports.
 * The studio renders the frames (feature video-studio), Rust encodes them with FFmpeg and reports the progress.
 */

export type VideoDone = { path: string; bytes: number; ms: number };
/** `shortSide` defaults to the project's own resolution (Format panel). */
export type VideoExportChoice = { format: 'mp4' | 'gif'; shortSide?: number };

/** One video renders at a time (it uses the GPU and FFmpeg); finished cards leave by themselves. */
export const videoJobs = new JobQueue<VideoDone>(1, (jobs) => useStore.setState({ videoJobs: jobs }), (job) => {
  if (job.state === 'done' || job.state === 'cancelled') setTimeout(() => videoJobs.dismiss(job.id), job.state === 'done' ? 8000 : 2500);
});

const slug = (name: string) => name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '') || 'video';
const isCancel = (e: unknown) => (e as { name?: string })?.name === 'AbortError' || /cancel/i.test((e as Error)?.message ?? '');

/** Asks where to save (unless `path` is given, as for the agent's `video_export`), then queues the job. */
export async function startVideoExport(project: VideoProject, choice: VideoExportChoice, path?: string): Promise<void> {
  const target = path ?? (await getPlatform().files.saveDialog(`${slug(project.spec.name)}.${choice.format}`));
  if (!target) return;
  const file = target.slice(Math.max(target.lastIndexOf('\\'), target.lastIndexOf('/')) + 1);
  const jobId = `video-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`;
  const control = { abort: new AbortController(), encoderJob: '' };
  videoJobs.add(jobId, file, async ({ progress }) => {
    control.abort = new AbortController();
    const off = onVideoExportProgress((p) => { if (p.job_id === control.encoderJob) progress({ phase: p.phase, done: p.done, total: p.total }); });
    const started = performance.now();
    try {
      const options: VideoExportOptions = {
        project, format: choice.format, shortSide: choice.shortSide ?? project.spec.resolution, path: target, signal: control.abort.signal,
        onProgress: () => {}, onJob: (id) => { control.encoderJob = id; },
      };
      const out = await exportVideo(options);
      return { path: out.path, bytes: out.bytes, ms: Math.round(performance.now() - started) };
    } catch (e) {
      if (isCancel(e)) return CANCELLED;
      throw e;
    } finally {
      off();
    }
  }, () => { control.abort.abort(); if (control.encoderJob) void cancelVideoExport(control.encoderJob); });
}

/** `video_export` from the agent: load the project and run it with the path the tool chose. */
export async function runAgentExport(intent: { videoId: string; format: 'mp4' | 'gif'; shortSide: number; path: string }): Promise<void> {
  try {
    const project = await getVideo(intent.videoId);
    await startVideoExport(project, { format: intent.format, shortSide: intent.shortSide }, intent.path);
  } catch (e) {
    toast(`Video export failed: ${(e as Error).message}`, 'error');
  }
}
