import type { Clip, VideoSpec } from '@archa/bindings';
import {
  type DragEvent,
  type PointerEvent,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import {
  addClip,
  addTrack,
  compositionDuration,
  duplicateClip,
  findClip,
  makeTextClip,
  moveClip,
  removeClip,
  setTrackHidden,
  splitAt,
  usedClipIds,
} from '../engine/clips';
import { useAssetDrop } from '../hooks/useAssetDrop';
import { useTimelineViewStore } from '../state/timelineViewStore';
import { cn } from './cn';
import {
  applyDragCommit,
  clamp,
  type DragMode,
  type DragResult,
  type DragState,
  HEADER_WIDTH,
  KeyframeLane,
  KeyframeLaneHeader,
  MAX_ZOOM,
  MIN_ZOOM,
  pxToTime,
  ROW_HEIGHT,
  RULER_HEIGHT,
  resolveDrag,
  TIMELINE_MAX_HEIGHT,
  TimelineRuler,
  TimelineToolbar,
  TrackHeader,
  TrackLane,
  timeToPx,
} from './timeline/index';
import { listTrackTransitions } from './transitions/transitionOptions';

export interface TimelineProps {
  spec: VideoSpec;
  playhead: number;
  playing: boolean;
  selectedClipId: string | null;
  canUndo: boolean;
  canRedo: boolean;
  onTogglePlay: () => void;
  onSeek: (t: number) => void;
  onSelectClip: (id: string | null) => void;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) => void;
  onUndo: () => void;
  onRedo: () => void;
}

export function Timeline({
  spec,
  playhead,
  playing,
  selectedClipId,
  canUndo,
  canRedo,
  onTogglePlay,
  onSeek,
  onSelectClip,
  onUpdateSpec,
  onUndo,
  onRedo,
}: TimelineProps) {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const laneAreaRef = useRef<HTMLDivElement | null>(null);
  const pxPerSecond = useTimelineViewStore((s) => s.pxPerSecond);
  const snapEnabled = useTimelineViewStore((s) => s.snapEnabled);
  const setZoom = useTimelineViewStore((s) => s.setZoom);
  const zoomBy = useTimelineViewStore((s) => s.zoomBy);
  const fitTo = useTimelineViewStore((s) => s.fitTo);
  const toggleSnap = useTimelineViewStore((s) => s.toggleSnap);

  const [viewportWidth, setViewportWidth] = useState(640);
  const [dragState, setDragState] = useState<DragState | null>(null);
  const [draft, setDraft] = useState<DragResult | null>(null);
  const draftRef = useRef<DragResult | null>(null);
  const dragRef = useRef<DragState | null>(null);
  const specRef = useRef(spec);
  specRef.current = spec;
  const playheadRef = useRef(playhead);
  playheadRef.current = playhead;
  const snapRef = useRef(snapEnabled);
  snapRef.current = snapEnabled;
  const zoomRef = useRef(pxPerSecond);
  zoomRef.current = pxPerSecond;

  const total = useMemo(() => compositionDuration(spec), [spec]);
  const displayTracks = useMemo(() => [...spec.tracks].reverse(), [spec.tracks]);
  const selectedFound = useMemo(
    () => (selectedClipId ? findClip(spec, selectedClipId) : null),
    [selectedClipId, spec],
  );
  const selectedClip = selectedFound?.clip ?? null;
  const selectedShot = useMemo(() => {
    if (selectedClip?.kind !== 'scene' || !selectedClip.shotId) return null;
    return spec.shots.find((s) => s.id === selectedClip.shotId) ?? null;
  }, [selectedClip, spec.shots]);
  const hasSelectedKeyframes = useMemo(() => {
    if (!selectedClip?.keyframes) return false;
    return Object.values(selectedClip.keyframes).some((list) => list.length > 0);
  }, [selectedClip]);
  const totalClips = useMemo(
    () => spec.tracks.reduce((sum, t) => sum + t.clips.length, 0),
    [spec.tracks],
  );
  const timelineWidth = useMemo(() => {
    const content = timeToPx(Math.max(total + 2, 10), pxPerSecond);
    return Math.max(viewportWidth, Math.ceil(content));
  }, [pxPerSecond, total, viewportWidth]);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const measure = () => setViewportWidth(Math.max(120, el.clientWidth));
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Auto-scroll to keep playhead visible while playing.
  useEffect(() => {
    if (!playing) return;
    const el = scrollRef.current;
    if (!el) return;
    const x = timeToPx(playhead, pxPerSecond);
    const left = el.scrollLeft;
    const right = left + el.clientWidth;
    if (x < left + 16) {
      el.scrollLeft = Math.max(0, x - 32);
    } else if (x > right - 24) {
      el.scrollLeft = Math.max(0, x - el.clientWidth * 0.25);
    }
  }, [playhead, playing, pxPerSecond]);

  const assetDrop = useAssetDrop(spec, pxPerSecond, onUpdateSpec, onSelectClip);

  const handleFit = useCallback(() => {
    fitTo(Math.max(total, 1), viewportWidth);
    if (scrollRef.current) scrollRef.current.scrollLeft = 0;
  }, [fitTo, total, viewportWidth]);

  const handleWheel = useCallback(
    (e: React.WheelEvent<HTMLDivElement>) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      const el = scrollRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      const cursorX = e.clientX - rect.left;
      const anchorTime = pxToTime(el.scrollLeft + cursorX, zoomRef.current);
      const factor = e.deltaY < 0 ? 1.15 : 1 / 1.15;
      const nextZoom = clamp(zoomRef.current * factor, MIN_ZOOM, MAX_ZOOM);
      setZoom(nextZoom);
      requestAnimationFrame(() => {
        if (scrollRef.current) {
          scrollRef.current.scrollLeft = Math.max(0, timeToPx(anchorTime, nextZoom) - cursorX);
        }
      });
    },
    [setZoom],
  );

  const endDrag = useCallback(
    (commit: boolean) => {
      const currentDraft = draftRef.current;
      dragRef.current = null;
      draftRef.current = null;
      setDragState(null);
      setDraft(null);
      if (commit && currentDraft) {
        onUpdateSpec((prev) => applyDragCommit(prev, currentDraft));
      }
    },
    [onUpdateSpec],
  );

  useEffect(() => {
    if (!dragState) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        endDrag(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [dragState, endDrag]);

  const handleStartDrag = useCallback(
    (e: PointerEvent<HTMLElement>, clip: Clip, trackId: string, mode: DragMode) => {
      const target = e.currentTarget;
      target.setPointerCapture(e.pointerId);
      const state: DragState = {
        clipId: clip.id,
        mode,
        originStart: clip.start,
        originDuration: clip.duration,
        originTrackId: trackId,
        originClientX: e.clientX,
        originClientY: e.clientY,
      };
      dragRef.current = state;
      draftRef.current = null;
      setDragState(state);

      const onMove = (ev: globalThis.PointerEvent) => {
        const active = dragRef.current;
        if (!active) return;
        const result = resolveDrag(
          specRef.current,
          active,
          ev.clientX,
          ev.clientY,
          zoomRef.current,
          playheadRef.current,
          snapRef.current,
          ev.altKey,
        );
        draftRef.current = result;
        setDraft(result);
      };

      const cleanup = () => {
        target.removeEventListener('pointermove', onMove);
        target.removeEventListener('pointerup', onUp);
        target.removeEventListener('pointercancel', onCancel);
      };

      const onUp = () => {
        cleanup();
        endDrag(true);
      };

      const onCancel = () => {
        cleanup();
        endDrag(false);
      };

      target.addEventListener('pointermove', onMove);
      target.addEventListener('pointerup', onUp);
      target.addEventListener('pointercancel', onCancel);
    },
    [endDrag],
  );

  const handleNudge = useCallback(
    (clipId: string, deltaSeconds: number) => {
      onUpdateSpec(
        (prev) => {
          const found = findClip(prev, clipId);
          if (!found) return prev;
          return moveClip(prev, clipId, Math.max(0, found.clip.start + deltaSeconds));
        },
        { coalesceKey: `nudge:${clipId}` },
      );
    },
    [onUpdateSpec],
  );

  const handleToggleHidden = useCallback(
    (trackId: string, hidden: boolean) => {
      onUpdateSpec((prev) => setTrackHidden(prev, trackId, hidden));
    },
    [onUpdateSpec],
  );

  const handleAddText = useCallback(() => {
    const clip = makeTextClip(playheadRef.current, usedClipIds(specRef.current));
    onUpdateSpec((prev) => addClip(prev, clip, null, playheadRef.current));
    onSelectClip(clip.id);
  }, [onSelectClip, onUpdateSpec]);

  const handleClearSelection = useCallback(() => {
    onSelectClip(null);
  }, [onSelectClip]);

  const handleTrackDrop = useCallback(
    (e: DragEvent, trackId: string | null) => {
      const el = scrollRef.current;
      const laneEl = laneAreaRef.current;
      const scrollLeft = el?.scrollLeft ?? 0;
      const left = laneEl ? laneEl.getBoundingClientRect().left + scrollLeft : 0;
      assetDrop.onTrackDrop(e, trackId, scrollLeft, left);
    },
    [assetDrop],
  );

  const playheadX = timeToPx(playhead, pxPerSecond);
  const snapLineX =
    draft && draft.snapTarget !== null ? timeToPx(draft.snapTarget, pxPerSecond) : null;

  return (
    <div className="flex flex-col overflow-hidden rounded-xl border border-line bg-panel">
      <TimelineToolbar
        playhead={playhead}
        total={total}
        fps={spec.fps}
        playing={playing}
        hasSelection={selectedClipId !== null}
        canUndo={canUndo}
        canRedo={canRedo}
        snapEnabled={snapEnabled}
        pxPerSecond={pxPerSecond}
        onTogglePlay={onTogglePlay}
        onSplit={() => onUpdateSpec((s) => splitAt(s, playhead, selectedClipId))}
        onDelete={() => {
          if (selectedClipId) onUpdateSpec((s) => removeClip(s, selectedClipId));
        }}
        onDuplicate={() => {
          if (selectedClipId) onUpdateSpec((s) => duplicateClip(s, selectedClipId));
        }}
        onUndo={onUndo}
        onRedo={onRedo}
        onAddText={handleAddText}
        onAddTrack={() => onUpdateSpec((s) => addTrack(s))}
        onToggleSnap={toggleSnap}
        onSetZoom={setZoom}
        onZoomBy={zoomBy}
        onFit={handleFit}
      />

      {assetDrop.notice && (
        <div
          role="status"
          className="flex items-center justify-between border-b border-line bg-warn/15 px-3 py-1.5 text-[11px] text-warn"
        >
          <span>{assetDrop.notice}</span>
          <button
            type="button"
            onClick={assetDrop.clearNotice}
            className="text-[11px] underline opacity-80 hover:opacity-100"
          >
            Dismiss
          </button>
        </div>
      )}

      <div
        className="flex min-h-0 overflow-y-auto"
        style={{ maxHeight: TIMELINE_MAX_HEIGHT }}
        onWheel={handleWheel}
      >
        <div
          className="sticky left-0 z-20 flex shrink-0 flex-col bg-panel"
          style={{ width: HEADER_WIDTH }}
        >
          <div
            style={{ height: RULER_HEIGHT }}
            className="shrink-0 border-b border-r border-line bg-panel-2 px-2 text-[10px] leading-[24px] text-fg-subtle"
          >
            Tracks
          </div>
          {displayTracks.map((track) => (
            <div key={track.id} className="flex flex-col">
              <TrackHeader track={track} onToggleHidden={handleToggleHidden} />
              {selectedFound?.track.id === track.id && selectedClip && hasSelectedKeyframes && (
                <KeyframeLaneHeader clip={selectedClip} shot={selectedShot} />
              )}
            </div>
          ))}
        </div>

        <div ref={scrollRef} className="min-w-0 flex-1 overflow-x-auto">
          <div ref={laneAreaRef} className="relative" style={{ width: timelineWidth }}>
            <TimelineRuler
              widthPx={timelineWidth}
              pxPerSecond={pxPerSecond}
              total={total}
              fps={spec.fps}
              playhead={playhead}
              onSeek={onSeek}
            />

            {displayTracks.map((track) => (
              <div key={track.id} className="flex flex-col">
                <TrackLane
                  track={track}
                  transitions={listTrackTransitions(spec, track)}
                  widthPx={timelineWidth}
                  pxPerSecond={pxPerSecond}
                  fps={spec.fps}
                  selectedClipId={selectedClipId}
                  draft={draft}
                  isDropHover={assetDrop.hoverTrackId === track.id}
                  onSelectClip={onSelectClip}
                  onStartDrag={handleStartDrag}
                  onNudge={handleNudge}
                  onClearSelection={handleClearSelection}
                  onDragOver={assetDrop.onTrackDragOver}
                  onDragLeave={assetDrop.onTrackDragLeave}
                  onDrop={handleTrackDrop}
                />
                {selectedFound?.track.id === track.id && selectedClip && hasSelectedKeyframes && (
                  <KeyframeLane
                    clip={selectedClip}
                    shot={selectedShot}
                    widthPx={timelineWidth}
                    pxPerSecond={pxPerSecond}
                    fps={spec.fps}
                    onSeek={onSeek}
                    onUpdateSpec={onUpdateSpec}
                  />
                )}
              </div>
            ))}

            <section
              aria-label="Drop zone for new track"
              onPointerDown={(e) => {
                if (e.target === e.currentTarget) handleClearSelection();
              }}
              onDragOver={(e) => assetDrop.onTrackDragOver(e, null)}
              onDragLeave={assetDrop.onTrackDragLeave}
              onDrop={(e) => handleTrackDrop(e, null)}
              style={{ minHeight: ROW_HEIGHT }}
              className={cn(
                'flex items-center px-3 text-[11px] text-fg-subtle transition-colors',
                assetDrop.hoverTrackId === 'new-track' && 'bg-accent-soft text-accent-fg',
              )}
            >
              {totalClips === 0
                ? 'Drop an image, video or audio asset here, or click Text to add a title.'
                : assetDrop.hoverTrackId === 'new-track'
                  ? 'Release to create a new track'
                  : ''}
            </section>

            {snapLineX !== null && (
              <div
                aria-hidden="true"
                style={{ left: snapLineX }}
                className="pointer-events-none absolute inset-y-0 z-20 w-px bg-warn"
              />
            )}

            <div
              aria-hidden="true"
              style={{ left: playheadX }}
              className="pointer-events-none absolute inset-y-0 z-30 w-0.5 -translate-x-1/2 bg-accent"
            />
          </div>
        </div>
      </div>
    </div>
  );
}
