import type { Clip, Track } from '@archa/bindings';
import type { DragEvent, PointerEvent } from 'react';
import { cn } from '../cn';
import { ClipBlock } from './ClipBlock';
import { ROW_HEIGHT } from './constants';
import type { DragMode, DragResult } from './dragMath';

export interface TrackLaneProps {
  track: Track;
  widthPx: number;
  pxPerSecond: number;
  fps: number;
  selectedClipId: string | null;
  draft: DragResult | null;
  isDropHover: boolean;
  onSelectClip: (clipId: string) => void;
  onStartDrag: (e: PointerEvent<HTMLElement>, clip: Clip, trackId: string, mode: DragMode) => void;
  onNudge: (clipId: string, deltaSeconds: number) => void;
  onClearSelection: () => void;
  onDragOver: (e: DragEvent, trackId: string) => void;
  onDragLeave: () => void;
  onDrop: (e: DragEvent, trackId: string) => void;
}

export function TrackLane({
  track,
  widthPx,
  pxPerSecond,
  fps,
  selectedClipId,
  draft,
  isDropHover,
  onSelectClip,
  onStartDrag,
  onNudge,
  onClearSelection,
  onDragOver,
  onDragLeave,
  onDrop,
}: TrackLaneProps) {
  return (
    <section
      aria-label={`Track ${track.name}`}
      style={{ width: widthPx, height: ROW_HEIGHT }}
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) onClearSelection();
      }}
      onDragOver={(e) => onDragOver(e, track.id)}
      onDragLeave={onDragLeave}
      onDrop={(e) => onDrop(e, track.id)}
      className={cn(
        'relative shrink-0 border-b border-line transition-colors',
        track.hidden && 'opacity-45',
        isDropHover ? 'bg-accent-soft' : 'bg-panel-2/40',
      )}
    >
      {track.clips.map((clip) => {
        const isDraftTarget = draft !== null && draft.clipId === clip.id;
        return (
          <ClipBlock
            key={clip.id}
            clip={clip}
            trackId={track.id}
            pxPerSecond={pxPerSecond}
            selected={clip.id === selectedClipId}
            fps={fps}
            draftStart={isDraftTarget ? draft.draftStart : undefined}
            draftDuration={isDraftTarget ? draft.draftDuration : undefined}
            onSelect={onSelectClip}
            onStartDrag={onStartDrag}
            onNudge={onNudge}
          />
        );
      })}
    </section>
  );
}
