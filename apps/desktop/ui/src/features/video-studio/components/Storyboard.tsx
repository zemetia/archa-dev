import type { VideoSpec } from '@archa/bindings';
import { useMemo } from 'react';
import { listPresets } from '../engine/camera/index';
import { buildStoryboard } from '../engine/storyboard';
import { formatTime } from '../state/playhead';
import { cn } from './cn';

export interface StoryboardProps {
  spec: VideoSpec;
  selectedClipId: string | null;
  onSelectClip: (clipId: string, start: number) => void;
}

const KIND_LABEL: Record<string, string> = {
  scene: 'Scene',
  video: 'Video',
  image: 'Image',
  text: 'Text',
  audio: 'Audio',
};

export function Storyboard({ spec, selectedClipId, onSelectClip }: StoryboardProps) {
  const { items, unusedShots } = useMemo(() => buildStoryboard(spec), [spec]);
  const presetLabels = useMemo(
    () => new Map(listPresets().map((preset) => [preset.id, preset.label])),
    [],
  );

  if (items.length === 0 && unusedShots.length === 0) {
    return (
      <div className="p-4 text-[12px] text-fg-muted">
        Nothing on the timeline yet. Ask the agent for a video, or drag assets from the Assets tab.
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-2 p-3">
      <ol className="m-0 flex list-none flex-col gap-1.5 p-0" aria-label="Storyboard clips">
        {items.map((item, index) => {
          const selected = item.clipId === selectedClipId;
          const detail =
            item.kind === 'scene' ? (presetLabels.get(item.detail) ?? item.detail) : item.detail;
          return (
            <li key={item.clipId}>
              {item.transitionIn && (
                <div className="mb-1 text-center text-[10px] text-fg-subtle">
                  ↓ {item.transitionIn} transition
                </div>
              )}
              <button
                type="button"
                aria-current={selected ? 'true' : undefined}
                onClick={() => onSelectClip(item.clipId, item.start)}
                className={cn(
                  'flex w-full flex-col gap-1 rounded-xl border p-2.5 text-left transition-colors',
                  selected
                    ? 'border-accent bg-panel-2 text-fg'
                    : 'border-line bg-panel text-fg hover:bg-panel-2',
                  item.hiddenTrack && 'opacity-50',
                )}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="truncate text-[12px] font-medium text-fg">
                    {index + 1}. {item.title}
                  </span>
                  <span className="shrink-0 text-[11px] tabular-nums text-fg-muted">
                    {item.duration.toFixed(1)}s
                  </span>
                </div>
                {item.description && (
                  <p className="line-clamp-2 text-[11px] leading-snug text-fg-muted">
                    {item.description}
                  </p>
                )}
                <div className="flex items-center justify-between gap-2 text-[11px] text-fg-muted">
                  <span className="truncate">
                    {KIND_LABEL[item.kind] ?? item.kind}
                    {detail ? ` · ${detail}` : ''}
                  </span>
                  <span className="shrink-0 tabular-nums">{formatTime(item.start)}</span>
                </div>
                {(item.effects.length > 0 || item.keyframes > 0) && (
                  <div className="flex flex-wrap gap-1 text-[10px] text-fg-subtle">
                    {item.effects.map((kind, i) => (
                      <span key={`${kind}-${i}`} className="rounded bg-panel-3 px-1.5 py-0.5">
                        {kind}
                      </span>
                    ))}
                    {item.keyframes > 0 && (
                      <span className="rounded bg-panel-3 px-1.5 py-0.5">
                        {item.keyframes} keyframes
                      </span>
                    )}
                  </div>
                )}
                <div className="text-[10px] text-fg-subtle">{item.trackName}</div>
              </button>
            </li>
          );
        })}
      </ol>
      {unusedShots.length > 0 && (
        <p className="text-[11px] leading-snug text-fg-muted">
          Not on the timeline: {unusedShots.map((s) => s.title || s.id).join(', ')}.
        </p>
      )}
    </div>
  );
}
