import { ChevronLeft, ChevronRight, Diamond } from 'lucide-react';
import type { KeyframeState } from '../engineBridge';
import { cn } from '../cn';

export interface KeyframeToggleProps {
  label: string;
  state: KeyframeState;
  prevTime: number | null;
  nextTime: number | null;
  onToggle: () => void;
  onJump: (t: number) => void;
}

export function KeyframeToggle({
  label,
  state,
  prevTime,
  nextTime,
  onToggle,
  onJump,
}: KeyframeToggleProps) {
  const stateLabel =
    state === 'on-key'
      ? `Remove keyframe for ${label}`
      : state === 'animated'
        ? `Add keyframe for ${label} at playhead`
        : `Animate ${label}`;

  return (
    <div className="flex shrink-0 items-center gap-0.5">
      <button
        type="button"
        disabled={prevTime === null}
        aria-label={`Previous keyframe for ${label}`}
        title="Previous keyframe"
        onClick={() => {
          if (prevTime !== null) onJump(prevTime);
        }}
        className="flex h-4 w-3.5 items-center justify-center rounded text-fg-subtle transition-colors hover:bg-panel-3 hover:text-fg disabled:pointer-events-none disabled:opacity-30"
      >
        <ChevronLeft className="h-2.5 w-2.5" />
      </button>

      <button
        type="button"
        aria-label={stateLabel}
        aria-pressed={state === 'on-key'}
        title={stateLabel}
        onClick={onToggle}
        className={cn(
          'flex h-4 w-4 items-center justify-center rounded transition-colors hover:bg-panel-3',
          state === 'on-key' && 'text-accent',
          state === 'animated' && 'text-accent/80',
          state === 'none' && 'text-fg-subtle hover:text-fg',
        )}
      >
        <Diamond
          className={cn(
            'h-3 w-3',
            state === 'on-key' && 'fill-current',
            state === 'animated' && 'stroke-[2.2]',
            state === 'none' && 'opacity-55',
          )}
        />
      </button>

      <button
        type="button"
        disabled={nextTime === null}
        aria-label={`Next keyframe for ${label}`}
        title="Next keyframe"
        onClick={() => {
          if (nextTime !== null) onJump(nextTime);
        }}
        className="flex h-4 w-3.5 items-center justify-center rounded text-fg-subtle transition-colors hover:bg-panel-3 hover:text-fg disabled:pointer-events-none disabled:opacity-30"
      >
        <ChevronRight className="h-2.5 w-2.5" />
      </button>
    </div>
  );
}
