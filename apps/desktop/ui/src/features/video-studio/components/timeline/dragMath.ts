import type { Clip, VideoSpec } from '@archa/bindings';
import {
  clipEnd,
  MIN_CLIP_SECONDS,
  moveClip,
  snapClipStart,
  snapPoints,
  snapTime,
  thresholdSeconds,
  trimClipEnd,
  trimClipStart,
} from '../../engine/clips/index';
import { ROW_HEIGHT } from './constants';

export type DragMode = 'move' | 'trim-start' | 'trim-end';

export interface DragState {
  clipId: string;
  mode: DragMode;
  originStart: number;
  originDuration: number;
  originTrackId: string;
  originClientX: number;
  originClientY: number;
}

export interface DragResult {
  clipId: string;
  mode: DragMode;
  draftStart: number;
  draftDuration: number;
  draftTrackId: string;
  snapTarget: number | null;
}

/**
 * Given a pointer Y offset inside the tracks container and the displayed track order
 * (top row = top layer = reverse of `spec.tracks`), returns the track id under the pointer.
 */
export function trackIdAtOffset(
  offsetY: number,
  displayTracks: readonly { id: string }[],
  rowHeight = ROW_HEIGHT,
): string | null {
  if (displayTracks.length === 0 || rowHeight <= 0) return null;
  const idx = Math.floor(offsetY / rowHeight);
  if (idx < 0 || idx >= displayTracks.length) return null;
  return displayTracks[idx]?.id ?? null;
}

export function resolveDrag(
  spec: VideoSpec,
  drag: DragState,
  clientX: number,
  clientY: number,
  pxPerSecond: number,
  playhead: number,
  snapEnabled: boolean,
  altKey: boolean,
): DragResult {
  const safePx = Math.max(1, pxPerSecond);
  const deltaSec = (clientX - drag.originClientX) / safePx;
  const useSnap = snapEnabled && !altKey;
  const points = useSnap ? snapPoints(spec, drag.clipId, playhead) : [];
  const threshold = useSnap ? thresholdSeconds(safePx) : 0;

  if (drag.mode === 'move') {
    const rawStart = Math.max(0, drag.originStart + deltaSec);
    const snapped = useSnap
      ? snapClipStart(rawStart, drag.originDuration, points, threshold)
      : { start: rawStart, target: null };
    const start = Math.max(0, snapped.start);

    const displayTracks = [...spec.tracks].reverse();
    const originRow = displayTracks.findIndex((t) => t.id === drag.originTrackId);
    const rowDelta = Math.round((clientY - drag.originClientY) / ROW_HEIGHT);
    const targetRow =
      originRow === -1 ? 0 : Math.min(displayTracks.length - 1, Math.max(0, originRow + rowDelta));
    const draftTrackId = displayTracks[targetRow]?.id ?? drag.originTrackId;

    return {
      clipId: drag.clipId,
      mode: drag.mode,
      draftStart: start,
      draftDuration: drag.originDuration,
      draftTrackId,
      snapTarget: snapped.target,
    };
  }

  const originEnd = drag.originStart + drag.originDuration;
  if (drag.mode === 'trim-start') {
    const rawStart = Math.max(
      0,
      Math.min(originEnd - MIN_CLIP_SECONDS, drag.originStart + deltaSec),
    );
    const snapped = useSnap
      ? snapTime(rawStart, points, threshold)
      : { time: rawStart, target: null };
    const start = Math.max(0, Math.min(originEnd - MIN_CLIP_SECONDS, snapped.time));
    return {
      clipId: drag.clipId,
      mode: drag.mode,
      draftStart: start,
      draftDuration: originEnd - start,
      draftTrackId: drag.originTrackId,
      snapTarget: snapped.target,
    };
  }

  const rawEnd = Math.max(drag.originStart + MIN_CLIP_SECONDS, originEnd + deltaSec);
  const snapped = useSnap ? snapTime(rawEnd, points, threshold) : { time: rawEnd, target: null };
  const end = Math.max(drag.originStart + MIN_CLIP_SECONDS, snapped.time);
  return {
    clipId: drag.clipId,
    mode: drag.mode,
    draftStart: drag.originStart,
    draftDuration: end - drag.originStart,
    draftTrackId: drag.originTrackId,
    snapTarget: snapped.target,
  };
}

export function applyDragCommit(spec: VideoSpec, result: DragResult): VideoSpec {
  if (result.mode === 'move') {
    return moveClip(spec, result.clipId, result.draftStart, result.draftTrackId);
  }
  if (result.mode === 'trim-start') {
    return trimClipStart(spec, result.clipId, result.draftStart);
  }
  return trimClipEnd(spec, result.clipId, result.draftStart + result.draftDuration);
}

export function previewClipRange(
  clip: Clip,
  draft: DragResult | null,
): { start: number; end: number } {
  if (!draft || draft.clipId !== clip.id) {
    return { start: clip.start, end: clipEnd(clip) };
  }
  return { start: draft.draftStart, end: draft.draftStart + draft.draftDuration };
}
