import type { VideoSummary } from '@archa/bindings';
import { Film } from 'lucide-react';
import { aspectLabel } from '../engine/aspect';
import { formatTime } from '../state/playhead';

export interface EmptyStateProps {
  projects: VideoSummary[];
  loading: boolean;
  error: string | null;
  onOpenProject: (id: string) => void;
}

export function EmptyState({ projects, loading, error, onOpenProject }: EmptyStateProps) {
  return (
    <div className="flex h-full w-full flex-col items-center justify-center gap-6 p-8 text-center">
      <div className="flex max-w-md flex-col items-center gap-3">
        <div className="flex h-12 w-12 items-center justify-center rounded-xl border border-line bg-panel text-accent">
          <Film className="h-6 w-6" />
        </div>
        <h2 className="text-[15px] font-semibold text-fg">Describe a video in the chat</h2>
        <p className="text-[12px] leading-relaxed text-fg-muted">
          Ask the assistant on the left to storyboard and animate a three.js video, or open an
          existing project below.
        </p>
      </div>

      {error && (
        <div className="max-w-md rounded-xl border border-red-500/40 bg-red-500/10 px-4 py-2 text-[12px] text-red-300">
          {error}
        </div>
      )}

      {loading ? (
        <p className="text-[12px] text-fg-muted">Loading projects...</p>
      ) : projects.length > 0 ? (
        <div className="w-full max-w-md rounded-xl border border-line bg-panel p-2 text-left">
          <div className="px-2 py-1.5 text-[11px] font-medium text-fg-muted">Recent projects</div>
          <div className="flex flex-col gap-1">
            {projects.map((item) => (
              <button
                key={item.id}
                type="button"
                onClick={() => onOpenProject(item.id)}
                className="flex items-center justify-between rounded-lg px-3 py-2 text-left transition-colors hover:bg-panel-2"
              >
                <div className="min-w-0">
                  <div className="truncate text-[12px] font-medium text-fg">{item.name}</div>
                  <div className="text-[11px] text-fg-muted">
                    {aspectLabel(item.aspect)} · {item.shots} shot{item.shots === 1 ? '' : 's'}
                  </div>
                </div>
                <span className="shrink-0 text-[11px] tabular-nums text-fg-muted">
                  {formatTime(item.duration)}
                </span>
              </button>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  );
}
