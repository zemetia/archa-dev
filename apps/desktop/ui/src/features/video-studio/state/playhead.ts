import type { Shot } from '@archa/bindings';
import type { ParamMap } from '../engine/types';

export interface AdvanceResult {
  playhead: number;
  playing: boolean;
}

/** Clamps a playhead timestamp to `[0, total]`, treating negative or non-finite values safely. */
export function clampPlayhead(t: number, total: number): number {
  const safeTotal = Number.isFinite(total) && total > 0 ? total : 0;
  if (!Number.isFinite(t)) return 0;
  if (t <= 0) return 0;
  if (t >= safeTotal) return safeTotal;
  return t;
}

/**
 * Advances the playhead by `deltaSeconds` and stops playback when reaching `total`.
 */
export function advancePlayhead(t: number, deltaSeconds: number, total: number): AdvanceResult {
  const safeTotal = Number.isFinite(total) && total > 0 ? total : 0;
  if (safeTotal === 0) return { playhead: 0, playing: false };
  const safeDelta = Number.isFinite(deltaSeconds) && deltaSeconds > 0 ? deltaSeconds : 0;
  const next = clampPlayhead(t + safeDelta, safeTotal);
  return {
    playhead: next,
    playing: next < safeTotal,
  };
}

/** Builds a `ParamMap` from a shot's `ParamSpec` list. */
export function paramsFromShot(shot: Shot | null | undefined): ParamMap {
  const params: ParamMap = {};
  if (!shot) return params;
  for (const spec of shot.params) {
    params[spec.key] = spec.value;
  }
  return params;
}

/** Formats seconds as `m:ss.d` (e.g. `0:04.2`). */
export function formatTime(seconds: number): string {
  const safe = Number.isFinite(seconds) && seconds > 0 ? seconds : 0;
  const mins = Math.floor(safe / 60);
  const secs = Math.floor(safe % 60);
  const tenths = Math.floor((safe - Math.floor(safe)) * 10);
  return `${mins}:${String(secs).padStart(2, '0')}.${tenths}`;
}
