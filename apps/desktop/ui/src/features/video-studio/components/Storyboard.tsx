import type { Shot } from '@archa/bindings';
import { useMemo } from 'react';
import { listPresets } from '../engine/camera/index';
import { buildSlots } from '../engine/timeline';
import { formatTime } from '../state/playhead';
import { cn } from './cn';

export interface StoryboardProps {
  shots: Shot[];
  selectedShotId: string | null;
  onSelectShot: (shotId: string, start: number) => void;
}

export function Storyboard({ shots, selectedShotId, onSelectShot }: StoryboardProps) {
  const slots = useMemo(() => buildSlots(shots), [shots]);
  const presetLabels = useMemo(() => {
    const map = new Map<string, string>();
    for (const preset of listPresets()) {
      map.set(preset.id, preset.label);
    }
    return map;
  }, []);

  if (shots.length === 0) {
    return (
      <div className="p-4 text-[12px] text-fg-muted">No shots yet. Describe them in chat.</div>
    );
  }

  return (
    <ul className="m-0 flex list-none flex-col gap-1.5 p-3" aria-label="Storyboard shots">
      {slots.map(({ index, shot, start }) => {
        const selected = shot.id === selectedShotId;
        const cameraLabel = presetLabels.get(shot.camera.preset) ?? shot.camera.preset;
        return (
          <li key={shot.id}>
            <button
              type="button"
              aria-current={selected ? 'true' : undefined}
              onClick={() => onSelectShot(shot.id, start)}
              className={cn(
                'flex w-full flex-col gap-1 rounded-xl border p-2.5 text-left transition-colors',
                selected
                  ? 'border-accent bg-panel-2 text-fg'
                  : 'border-line bg-panel text-fg hover:bg-panel-2',
              )}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="truncate text-[12px] font-medium text-fg">
                  {index + 1}. {shot.title}
                </span>
                <span className="shrink-0 text-[11px] tabular-nums text-fg-muted">
                  {shot.duration.toFixed(1)}s
                </span>
              </div>
              {shot.description && (
                <p className="line-clamp-2 text-[11px] leading-snug text-fg-muted">
                  {shot.description}
                </p>
              )}
              <div className="flex items-center justify-between text-[11px] text-fg-muted">
                <span>{cameraLabel}</span>
                <span className="tabular-nums">{formatTime(start)}</span>
              </div>
            </button>
          </li>
        );
      })}
    </ul>
  );
}
