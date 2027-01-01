import type { Aspect } from '@archa/bindings';
import { ASPECT_PRESETS, aspectLabel, aspectRatio } from '../engine/aspect';
import { cn } from './cn';

export interface RatioGridProps {
  value: Aspect;
  onChange: (aspect: Aspect) => void;
}

/** Small outline of the frame shape, longest side 16 px. */
function FrameIcon({ aspect }: { aspect: Aspect }) {
  const ratio = aspectRatio(aspect);
  const width = ratio >= 1 ? 16 : Math.round(16 * ratio);
  const height = ratio >= 1 ? Math.round(16 / ratio) : 16;
  return (
    <span
      aria-hidden="true"
      className="rounded-[2px] border border-current"
      style={{ width, height }}
    />
  );
}

export function RatioGrid({ value, onChange }: RatioGridProps) {
  const current = aspectLabel(value);
  return (
    <fieldset className="m-0 grid min-w-0 grid-cols-4 gap-1 border-0 p-0" aria-label="Aspect ratio">
      {ASPECT_PRESETS.map((preset) => {
        const active = aspectLabel(preset.aspect) === current;
        return (
          <button
            key={preset.label}
            type="button"
            aria-pressed={active}
            title={`${preset.label} · ${preset.useName}`}
            onClick={() => onChange(preset.aspect)}
            className={cn(
              'flex h-[52px] flex-col items-center justify-center gap-0.5 rounded-lg border text-[10px] transition-colors',
              active
                ? 'border-accent bg-accent/10 text-fg'
                : 'border-line bg-panel-2 text-fg-muted hover:bg-panel-3 hover:text-fg',
            )}
          >
            <span className="flex h-4 items-center">
              <FrameIcon aspect={preset.aspect} />
            </span>
            <span className="font-medium">{preset.label}</span>
            <span className="max-w-full truncate px-0.5 text-[9px] opacity-70">
              {preset.useName}
            </span>
          </button>
        );
      })}
    </fieldset>
  );
}
