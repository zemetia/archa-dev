import type { CameraPose, ParamMap } from '../types';

/**
 * Messages between the studio (host) and the sandbox iframe. The iframe has no network, no file access and an
 * opaque origin; everything it needs arrives here, everything it makes leaves here.
 */

export interface LoadedAsset {
  name: string;
  /** 2.5D depth, 0 = far, 1 = near. */
  depth: number;
  bitmap: ImageBitmap;
}

export interface SnapshotRequest {
  mime: 'image/jpeg' | 'image/png';
  /** 0..1, JPEG only. */
  quality: number;
}

export type HostMessage =
  | { type: 'init'; width: number; height: number; pixelRatio: number }
  | { type: 'resize'; width: number; height: number }
  | {
      type: 'load';
      shotId: string;
      code: string;
      params: ParamMap;
      assets: LoadedAsset[];
      duration: number;
      seed: number;
    }
  /** Renders the loaded shot twice at the same time and compares the pixels. */
  | { type: 'probe'; id: number }
  | {
      type: 'render';
      id: number;
      /** Seconds inside the shot. */
      t: number;
      pose: CameraPose;
      params: ParamMap;
      snapshot?: SnapshotRequest;
    }
  | { type: 'dispose' };

export type SandboxStage = 'init' | 'load' | 'setup' | 'render';

export type SandboxMessage =
  | { type: 'ready' }
  | { type: 'loaded'; shotId: string }
  | { type: 'probed'; id: number; deterministic: boolean }
  | { type: 'rendered'; id: number; buffer?: ArrayBuffer }
  | { type: 'error'; id?: number; stage: SandboxStage; message: string };

export function isSandboxMessage(data: unknown): data is SandboxMessage {
  return (
    typeof data === 'object' &&
    data !== null &&
    typeof (data as { type?: unknown }).type === 'string'
  );
}
