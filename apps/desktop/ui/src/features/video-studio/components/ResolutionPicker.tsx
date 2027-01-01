import { RESOLUTION_PRESETS } from '../engine/format';
import { cn } from './cn';

export interface ResolutionPickerProps {
  value: number;
  onChange: (resolution: number) => void;
}

export function ResolutionPicker({ value, onChange }: ResolutionPickerProps) {
  return (
    <fieldset
      className="m-0 grid min-w-0 grid-cols-5 gap-0.5 rounded-lg border-0 bg-panel-2 p-0.5"
      aria-label="Resolution"
    >
      {RESOLUTION_PRESETS.map((preset) => (
        <button
          key={preset.value}
          type="button"
          aria-pressed={value === preset.value}
          onClick={() => onChange(preset.value)}
          className={cn(
            'rounded-md py-1 text-[11px] font-medium transition-colors',
            value === preset.value
              ? 'bg-accent text-white'
              : 'text-fg-muted hover:bg-panel-3 hover:text-fg',
          )}
        >
          {preset.label}
        </button>
      ))}
    </fieldset>
  );
}
