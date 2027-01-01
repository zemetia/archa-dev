import type { VideoProject } from '@archa/bindings';
import { readVideoAsset } from '../api/videoApi';
import { exportSize } from '../engine/aspect';
import { cameraAt } from '../engine/camera/index';
import { SandboxHost } from '../engine/sandbox/SandboxHost';
import { paramsFromShot } from '../state/playhead';
import { loadShotInto } from '../state/shotLoader';

const POSTER_SHORT_SIDE = 720;
/** Where in the first shot the poster is taken: past the opening, before the end. */
const POSTER_POSITION = 0.45;

function toDataUrl(bytes: ArrayBuffer): string {
  let binary = '';
  const view = new Uint8Array(bytes);
  for (let i = 0; i < view.length; i += 0x8000) {
    binary += String.fromCharCode(...view.subarray(i, i + 0x8000));
  }
  return `data:image/jpeg;base64,${btoa(binary)}`;
}

/** One frame of the video as a JPEG data URL, for "Place on canvas" (the poster of the animation node). */
export async function renderPosterDataUrl(project: VideoProject): Promise<string> {
  const { spec } = project;
  const shot = spec.shots[0];
  const size = exportSize(spec.aspect, POSTER_SHORT_SIDE);
  if (!shot || !size) throw new Error('This video has no frame to show yet.');
  const host = await SandboxHost.create({
    parent: document.body,
    width: size.width,
    height: size.height,
    pixelRatio: 1,
    visible: false,
  });
  try {
    await loadShotInto(host, shot, project.scenes[shot.id] ?? '', (file) =>
      readVideoAsset(spec.id, file),
    );
    const t = shot.duration * POSTER_POSITION;
    const bytes = await host.snapshot({
      t,
      pose: cameraAt(shot.camera, t, shot.duration),
      params: paramsFromShot(shot),
      mime: 'image/jpeg',
      quality: 0.92,
    });
    return toDataUrl(bytes);
  } finally {
    host.dispose();
  }
}
