import { Link2, Link2Off } from 'lucide-react';
import { useEffect, useState } from 'react';
import { applyPixelEdit, type FormatChange, outputSize, pixelError } from '../engine/format';
import { cn } from './cn';

export interface CustomSizeProps {
  value: FormatChange;
  onChange: (next: FormatChange) => void;
}

interface FieldProps {
  label: string;
  pixels: number;
  onCommit: (value: number) => void;
}

function PixelField({ label, pixels, onCommit }: FieldProps) {
  const [text, setText] = useState(String(pixels));
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    setText(String(pixels));
    setError(null);
  }, [pixels]);
  const commit = () => {
    const n = Number(text);
    const problem = pixelError(n);
    setError(problem);
    if (!problem && n !== pixels) onCommit(n);
  };
  return (
    <label className="flex min-w-0 flex-1 flex-col gap-0.5 text-[10px] text-fg-muted">
      {label}
      <input
        inputMode="numeric"
        value={text}
        aria-label={`${label} in pixels`}
        aria-invalid={error !== null}
        onChange={(e) => setText(e.target.value.replace(/[^\d]/g, ''))}
        onBlur={commit}
        onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
        className={cn(
          'h-7 w-full min-w-0 rounded-lg border bg-panel-2 px-2 text-[11px] text-fg outline-none focus:border-accent',
          error ? 'border-red-500' : 'border-line',
        )}
      />
      {error && <span className="text-[10px] text-red-400">{error}</span>}
    </label>
  );
}

/** Free size: pixel width and height with a ratio lock. Unlocked edits change the ratio. */
export function CustomSize({ value, onChange }: CustomSizeProps) {
  const [locked, setLocked] = useState(true);
  const size = outputSize(value.aspect, value.resolution);
  if (!size) return null;
  const edit = (axis: 'width' | 'height') => (pixels: number) => {
    const next = applyPixelEdit(value, { axis, value: pixels }, locked);
    if (next) onChange(next);
  };
  const Icon = locked ? Link2 : Link2Off;
  return (
    <div className="flex items-end gap-1.5">
      <PixelField label="Width" pixels={size.width} onCommit={edit('width')} />
      <button
        type="button"
        aria-pressed={locked}
        aria-label={locked ? 'Ratio locked' : 'Ratio unlocked'}
        title={
          locked ? 'Ratio locked: size changes keep the ratio' : 'Unlocked: size sets a new ratio'
        }
        onClick={() => setLocked((v) => !v)}
        className={cn(
          'flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-line',
          locked ? 'bg-accent/10 text-fg' : 'bg-panel-2 text-fg-muted',
        )}
      >
        <Icon className="h-3.5 w-3.5" />
      </button>
      <PixelField label="Height" pixels={size.height} onCommit={edit('height')} />
    </div>
  );
}
