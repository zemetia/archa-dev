import type { Clip, VideoSpec } from '@archa/bindings';
import { type DragEvent, useCallback, useEffect, useRef, useState } from 'react';
import { ASSET_DRAG_TYPE, lookupAsset, readDraggedPaths } from '../../assets';
import { probeVideo } from '../api/videoApi';
import { pxToTime } from '../components/timeline/geometry';
import { addClip, clipFromAsset, usedClipIds } from '../engine/clips';

export interface AssetDropState {
  hoverTrackId: string | 'new-track' | null;
  notice: string | null;
  clearNotice: () => void;
  hasAssetPayload: (e: DragEvent) => boolean;
  onTrackDragOver: (e: DragEvent, trackId: string | null) => void;
  onTrackDragLeave: () => void;
  onTrackDrop: (
    e: DragEvent,
    trackId: string | null,
    scrollLeft: number,
    containerLeft: number,
  ) => void;
}

const NOTICE_MS = 4000;
const UNSUPPORTED_MSG = '3D models and fonts cannot go on the timeline yet.';

function isUnsupportedKind(kind: string): boolean {
  return (
    kind === 'model3d' ||
    kind === 'font' ||
    kind === 'texture' ||
    kind === 'scene' ||
    kind === 'other'
  );
}

export function useAssetDrop(
  spec: VideoSpec,
  pxPerSecond: number,
  onUpdateSpec: (fn: (s: VideoSpec) => VideoSpec) => void,
  onSelectClip: (id: string | null) => void,
): AssetDropState {
  const [hoverTrackId, setHoverTrackId] = useState<string | 'new-track' | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const noticeTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const specRef = useRef(spec);
  specRef.current = spec;

  const showNotice = useCallback((msg: string) => {
    setNotice(msg);
    if (noticeTimer.current !== null) clearTimeout(noticeTimer.current);
    noticeTimer.current = setTimeout(() => {
      setNotice(null);
      noticeTimer.current = null;
    }, NOTICE_MS);
  }, []);

  useEffect(
    () => () => {
      if (noticeTimer.current !== null) clearTimeout(noticeTimer.current);
    },
    [],
  );

  const hasAssetPayload = useCallback((e: DragEvent) => {
    return Array.from(e.dataTransfer.types).includes(ASSET_DRAG_TYPE);
  }, []);

  const onTrackDragOver = useCallback(
    (e: DragEvent, trackId: string | null) => {
      if (!hasAssetPayload(e)) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = 'copy';
      setHoverTrackId(trackId ?? 'new-track');
    },
    [hasAssetPayload],
  );

  const onTrackDragLeave = useCallback(() => {
    setHoverTrackId(null);
  }, []);

  const onTrackDrop = useCallback(
    (e: DragEvent, trackId: string | null, scrollLeft: number, containerLeft: number) => {
      setHoverTrackId(null);
      const paths = readDraggedPaths(e.dataTransfer);
      if (paths.length === 0) return;
      e.preventDefault();
      e.stopPropagation();

      const dropX = e.clientX - containerLeft + scrollLeft;
      const startTime = Math.max(0, pxToTime(dropX, pxPerSecond));

      void (async () => {
        let cursor = startTime;
        let lastId: string | null = null;
        let sawUnsupported = false;

        for (const path of paths) {
          const entry = await lookupAsset(path).catch(() => null);
          if (!entry) continue;

          if (isUnsupportedKind(entry.kind)) {
            sawUnsupported = true;
            continue;
          }

          let duration = entry.duration ?? null;
          if ((entry.kind === 'video' || entry.kind === 'audio') && (!duration || duration <= 0)) {
            const probed = await probeVideo(path).catch(() => null);
            if (probed && probed.duration > 0) {
              duration = probed.duration;
            }
          }

          const used = usedClipIds(specRef.current);
          const clip: Clip | null = clipFromAsset(
            { path: entry.path, kind: entry.kind, duration },
            cursor,
            used,
          );
          if (!clip) {
            sawUnsupported = true;
            continue;
          }

          const dropStart = cursor;
          onUpdateSpec((prev) => addClip(prev, clip, trackId, dropStart));
          lastId = clip.id;
          cursor += clip.duration;
        }

        if (lastId) onSelectClip(lastId);
        if (sawUnsupported) showNotice(UNSUPPORTED_MSG);
      })();
    },
    [onSelectClip, onUpdateSpec, pxPerSecond, showNotice],
  );

  return {
    hoverTrackId,
    notice,
    clearNotice: useCallback(() => setNotice(null), []),
    hasAssetPayload,
    onTrackDragOver,
    onTrackDragLeave,
    onTrackDrop,
  };
}
