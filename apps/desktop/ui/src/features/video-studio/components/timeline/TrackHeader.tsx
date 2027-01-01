import type { Track } from '@archa/bindings';
import { Eye, EyeOff } from 'lucide-react';
import { cn } from '../cn';
import { HEADER_WIDTH, ROW_HEIGHT } from './constants';

export interface TrackHeaderProps {
  track: Track;
  onToggleHidden: (trackId: string, hidden: boolean) => void;
}

export function TrackHeader({ track, onToggleHidden }: TrackHeaderProps) {
  return (
    <div
      style={{ width: HEADER_WIDTH, height: ROW_HEIGHT }}
      className={cn(
        'flex shrink-0 items-center justify-between gap-1.5 border-b border-r border-line bg-panel px-2',
        track.hidden && 'opacity-55',
      )}
    >
      <span className="truncate text-[11px] font-medium text-fg" title={track.name}>
        {track.name}
      </span>
      <button
        type="button"
        onClick={() => onToggleHidden(track.id, !track.hidden)}
        aria-label={track.hidden ? `Show ${track.name}` : `Hide ${track.name}`}
        aria-pressed={track.hidden}
        title={track.hidden ? 'Show track' : 'Hide track'}
        className="flex h-6 w-6 shrink-0 items-center justify-center rounded text-fg-muted transition-colors hover:bg-panel-3 hover:text-fg"
      >
        {track.hidden ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
      </button>
    </div>
  );
}
