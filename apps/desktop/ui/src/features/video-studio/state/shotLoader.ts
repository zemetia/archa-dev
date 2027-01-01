import type { Shot } from '@archa/bindings';
import type { LoadedAsset } from '../engine/sandbox/protocol';
import type { SandboxHost } from '../engine/sandbox/SandboxHost';
import { paramsFromShot } from './playhead';

/** Fixed seed: `ctx.rand` gives the same numbers in preview and export. */
export const SCENE_SEED = 1;

/** Decodes a shot's pictures; one that fails to read or decode is skipped (the scene shows its own error). */
async function decodeAssets(
  shot: Shot,
  readAsset: (file: string) => Promise<ArrayBuffer>,
): Promise<LoadedAsset[]> {
  const out: LoadedAsset[] = [];
  for (const ref of shot.assets) {
    try {
      const bitmap = await createImageBitmap(new Blob([await readAsset(ref.file)]), {
        imageOrientation: 'flipY', // three.js ignores Texture.flipY for ImageBitmap
      });
      out.push({ name: ref.name, depth: ref.depth ?? 0.5, bitmap });
    } catch {
      /* skipped: see above */
    }
  }
  return out;
}

/** Sends a shot's code, parameters and pictures to the sandbox. Preview and export both go through here. */
export async function loadShotInto(
  host: SandboxHost,
  shot: Shot,
  code: string,
  readAsset: (file: string) => Promise<ArrayBuffer>,
): Promise<void> {
  await host.loadShot({
    shotId: shot.id,
    code,
    params: paramsFromShot(shot),
    assets: await decodeAssets(shot, readAsset),
    duration: shot.duration,
    seed: SCENE_SEED,
  });
}
