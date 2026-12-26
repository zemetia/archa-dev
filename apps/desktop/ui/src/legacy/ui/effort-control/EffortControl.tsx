import type { PointerEvent } from 'react';
import { cn } from '../controls';
import {
  DEFAULT_EFFORT_LABELS,
  fillShare,
  levelAtPointer,
  normalizeEffortOptions,
  sliderKey,
  type EffortOption,
} from './effort-logic';

export type EffortControlVariant = 'slider' | 'segmented';

export interface EffortControlProps {
  /** Human-readable target name for `aria-label` (e.g. model label). */
  label: string;
  /** Level keys or explicit `{ value, label }` definitions — add/remove levels here effortlessly. */
  levels: readonly (string | EffortOption)[];
  value: string;
  onChange: (level: string) => void;
  /** Visual presentation: equal-segment `slider` (default) or compact `segmented` buttons. */
  variant?: EffortControlVariant;
  /** Optional label override map for string level keys. */
  labels?: Readonly<Record<string, string>>;
  disabled?: boolean;
  className?: string;
}

/**
 * Reusable level/effort selector. Adding, removing, or renaming levels only requires changing `levels`
 * (or passing `labels`); layout adapts automatically to any number of levels.
 */
export function EffortControl({
  label,
  levels,
  value,
  onChange,
  variant = 'slider',
  labels = DEFAULT_EFFORT_LABELS,
  disabled = false,
  className,
}: EffortControlProps) {
  const options = normalizeEffortOptions(levels, labels);
  const n = options.length;
  if (n === 0) return null;

  const at = Math.max(0, options.findIndex((o) => o.value === value));
  const current = options[at]!;
  const pick = (i: number) => {
    if (disabled) return;
    const next = options[i];
    if (next && next.value !== value) onChange(next.value);
  };

  if (variant === 'segmented') {
    return (
      <div
        role="radiogroup"
        aria-label={`Effort for ${label}`}
        className={cn(
          'grid w-full gap-0.5 rounded-lg border border-line bg-panel p-0.5',
          disabled && 'opacity-50',
          className,
        )}
        style={{ gridTemplateColumns: `repeat(${n}, minmax(0, 1fr))` }}
      >
        {options.map((opt, i) => {
          const selected = i === at;
          return (
            <button
              key={opt.value}
              type="button"
              role="radio"
              aria-checked={selected}
              disabled={disabled}
              data-level={opt.value}
              onClick={() => pick(i)}
              onKeyDown={(e) => {
                const next = sliderKey(e.key, at, n);
                if (next === null) return;
                e.preventDefault();
                e.stopPropagation();
                pick(next);
              }}
              className={cn(
                'h-6 truncate rounded-md px-1 text-[10.5px] transition-colors',
                selected
                  ? 'bg-accent-soft font-medium text-fg ring-1 ring-accent/40'
                  : 'text-fg-subtle hover:bg-panel-3 hover:text-fg-muted',
              )}
            >
              {opt.label}
            </button>
          );
        })}
      </div>
    );
  }

  const fromPointer = (e: PointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    pick(levelAtPointer(e.clientX, r.left, r.width, n));
  };
  const inset = `${50 / n}%`;

  return (
    <div
      role="slider"
      tabIndex={disabled ? -1 : 0}
      aria-label={`Effort for ${label}`}
      aria-valuemin={0}
      aria-valuemax={n - 1}
      aria-valuenow={at}
      aria-valuetext={current.label}
      aria-disabled={disabled || undefined}
      onKeyDown={(e) => {
        if (disabled) return;
        const next = sliderKey(e.key, at, n);
        if (next === null) return;
        e.preventDefault();
        e.stopPropagation();
        pick(next);
      }}
      onPointerDown={(e) => {
        if (disabled) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        fromPointer(e);
      }}
      onPointerMove={(e) => {
        if (!disabled && e.currentTarget.hasPointerCapture(e.pointerId)) fromPointer(e);
      }}
      className={cn(
        'relative w-full cursor-pointer touch-none select-none rounded-md outline-none focus-visible:ring-2 focus-visible:ring-accent',
        disabled && 'cursor-not-allowed opacity-50',
        className,
      )}
    >
      {/* Track between the first and last dot, and the part filled up to the selected one. */}
      <div className="pointer-events-none absolute top-[6px] h-px bg-line" style={{ left: inset, right: inset }}>
        <div className="h-px bg-accent" style={{ width: `${fillShare(at, n) * 100}%` }} />
      </div>
      <div className="grid" style={{ gridTemplateColumns: `repeat(${n}, minmax(0, 1fr))` }}>
        {options.map((opt, i) => (
          <div key={opt.value} data-level={opt.value} className="pointer-events-none flex min-w-0 flex-col items-center">
            <span
              className={cn(
                'h-3 w-3 rounded-full ring-2 transition-colors',
                i === at
                  ? 'bg-accent ring-accent/40'
                  : i < at
                    ? 'bg-accent ring-transparent'
                    : 'bg-panel-3 ring-line',
              )}
            />
            <span
              className={cn(
                'mt-1 whitespace-nowrap text-center text-[10px] text-fg-subtle',
                i === at && 'font-medium text-fg',
              )}
            >
              {opt.label}
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}

/** Backwards-compatible alias for the default equal-segment slider variant. */
export function EffortSlider(props: Omit<EffortControlProps, 'variant'>) {
  return <EffortControl {...props} variant="slider" />;
}
