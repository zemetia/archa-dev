import type { ReactNode } from 'react';

export interface SliderNumberRowProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  suffix?: string;
  leading?: ReactNode;
  onChange: (value: number) => void;
}

export function SliderNumberRow({
  label,
  value,
  min,
  max,
  step,
  suffix = '',
  leading,
  onChange,
}: SliderNumberRowProps) {
  const clampVal = (n: number) => {
    if (!Number.isFinite(n)) return value;
    return Math.min(max, Math.max(min, n));
  };
  const formatted = Number.isInteger(step) ? String(Math.round(value)) : Number(value.toFixed(2));

  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center justify-between gap-2 text-[11px]">
        <div className="flex min-w-0 items-center gap-1.5">
          {leading}
          <span className="truncate text-fg-muted">{label}</span>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <input
            type="number"
            min={min}
            max={max}
            step={step}
            value={formatted}
            aria-label={`${label} value`}
            onChange={(e) => onChange(clampVal(Number(e.target.value)))}
            className="h-5 w-14 rounded border border-line bg-panel-2 px-1 text-right text-[11px] tabular-nums text-fg outline-none focus:border-accent"
          />
          {suffix && <span className="text-[10px] text-fg-subtle">{suffix}</span>}
        </div>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        aria-label={label}
        onChange={(e) => onChange(clampVal(Number(e.target.value)))}
        className="h-1.5 w-full cursor-pointer appearance-none rounded-lg bg-panel-3 accent-accent"
      />
    </div>
  );
}
