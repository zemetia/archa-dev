import type { Aspect } from '@archa/bindings';
import { useEffect, useState } from 'react';
import { ASPECT_PRESETS, aspectLabel, parseAspect } from '../engine/aspect';
import { cn } from './cn';

export interface AspectPickerProps {
  value: Aspect;
  onChange: (aspect: Aspect) => void;
}

export function AspectPicker({ value, onChange }: AspectPickerProps) {
  const currentLabel = aspectLabel(value);
  const [text, setText] = useState(currentLabel);
  const [invalid, setInvalid] = useState(false);

  useEffect(() => {
    setText(currentLabel);
    setInvalid(false);
  }, [currentLabel]);

  const commitText = () => {
    const parsed = parseAspect(text);
    if (!parsed) {
      setInvalid(true);
      return;
    }
    setInvalid(false);
    setText(aspectLabel(parsed));
    if (parsed.width !== value.width || parsed.height !== value.height) {
      onChange(parsed);
    }
  };

  return (
    <fieldset className="m-0 flex min-w-0 items-center gap-1.5 border-0 p-0" aria-label="Aspect ratio">
      <div className="flex items-center gap-0.5 rounded-lg border border-line bg-panel-2 p-0.5">
        {ASPECT_PRESETS.map((preset) => {
          const active =
            preset.aspect.width === value.width && preset.aspect.height === value.height;
          return (
            <button
              key={preset.label}
              type="button"
              title={`Aspect ratio ${preset.label}`}
              aria-label={`Aspect ratio ${preset.label}`}
              aria-pressed={active}
              onClick={() => onChange({ width: preset.aspect.width, height: preset.aspect.height })}
              className={cn(
                'rounded-md px-2 py-1 text-[11px] font-medium transition-colors',
                active
                  ? 'bg-accent text-white'
                  : 'text-fg-muted hover:bg-panel-3 hover:text-fg',
              )}
            >
              {preset.label}
            </button>
          );
        })}
      </div>
      <input
        type="text"
        value={text}
        onChange={(e) => {
          setText(e.target.value);
          setInvalid(false);
        }}
        onBlur={commitText}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            commitText();
            e.currentTarget.blur();
          }
          if (e.key === 'Escape') {
            setText(currentLabel);
            setInvalid(false);
            e.currentTarget.blur();
          }
        }}
        aria-label="Custom aspect ratio (W x H)"
        aria-invalid={invalid}
        title="Custom aspect ratio, e.g. 9:16 or 1200 x 630"
        placeholder="W x H"
        className={cn(
          'h-7 w-20 rounded-lg border bg-panel-2 px-2 text-center text-[11px] text-fg outline-none focus:ring-1',
          invalid
            ? 'border-red-500/70 focus:ring-red-500/70'
            : 'border-line focus:border-accent focus:ring-accent',
        )}
      />
    </fieldset>
  );
}
