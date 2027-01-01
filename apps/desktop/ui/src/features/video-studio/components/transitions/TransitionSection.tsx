import type { Clip, TransitionKind, VideoSpec } from '@archa/bindings';
import {
  EASING_IDS,
  removeTransition,
  setTransition,
  TRANSITION_DURATION,
  TRANSITION_OPTIONS,
} from '../engineBridge';
import { SliderNumberRow } from '../SliderNumberRow';
import {
  findAdjacentNextClip,
  findTransitionForEdge,
  maxTransitionDuration,
} from './transitionOptions';

export interface TransitionSectionProps {
  spec: VideoSpec;
  clip: Clip;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) => void;
}

export function TransitionSection({ spec, clip, onUpdateSpec }: TransitionSectionProps) {
  const pair = findAdjacentNextClip(spec, clip.id);
  if (!pair) return null;

  const existing = findTransitionForEdge(spec, pair.from.id, pair.to.id);
  const maxDur = maxTransitionDuration(pair.from, pair.to);
  const defaultDur = Math.min(TRANSITION_DURATION.default, maxDur);
  const currentKind = existing?.kind ?? 'none';

  const handleKindChange = (value: string) => {
    if (value === 'none') {
      if (existing) onUpdateSpec((s) => removeTransition(s, existing.id));
      return;
    }
    const kind = value as TransitionKind;
    const duration = existing ? Math.min(existing.duration, maxDur) : defaultDur;
    const easing = existing?.easing ?? 'easeInOut';
    onUpdateSpec((s) => setTransition(s, pair.from.id, pair.to.id, kind, duration, easing).spec);
  };

  return (
    <section className="flex flex-col gap-2.5 rounded-xl border border-line bg-panel p-3">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[11px] font-semibold text-fg">Transition</span>
        <span className="truncate text-[10px] text-fg-subtle">→ {pair.to.name}</span>
      </div>

      <label className="flex items-center justify-between gap-2 text-[11px]">
        <span className="text-fg-muted">Type</span>
        <select
          value={currentKind}
          aria-label="Transition type"
          onChange={(e) => handleKindChange(e.target.value)}
          className="h-6 rounded border border-line bg-panel-2 px-1.5 text-[11px] text-fg outline-none focus:border-accent"
        >
          <option value="none">None</option>
          {TRANSITION_OPTIONS.map((opt) => (
            <option key={opt.kind} value={opt.kind}>
              {opt.label}
            </option>
          ))}
        </select>
      </label>

      {existing && (
        <>
          <SliderNumberRow
            label="Duration"
            value={Math.min(existing.duration, maxDur)}
            min={TRANSITION_DURATION.min}
            max={maxDur}
            step={0.05}
            suffix="s"
            onChange={(duration) => {
              onUpdateSpec(
                (s) =>
                  setTransition(
                    s,
                    pair.from.id,
                    pair.to.id,
                    existing.kind,
                    duration,
                    existing.easing,
                  ).spec,
                { coalesceKey: `tr:${existing.id}:duration` },
              );
            }}
          />

          <label className="flex items-center justify-between gap-2 text-[11px]">
            <span className="text-fg-muted">Easing</span>
            <select
              value={existing.easing || 'easeInOut'}
              aria-label="Transition easing"
              onChange={(e) => {
                onUpdateSpec(
                  (s) =>
                    setTransition(
                      s,
                      pair.from.id,
                      pair.to.id,
                      existing.kind,
                      existing.duration,
                      e.target.value,
                    ).spec,
                );
              }}
              className="h-6 rounded border border-line bg-panel-2 px-1.5 text-[11px] text-fg outline-none focus:border-accent"
            >
              {EASING_IDS.map((id) => (
                <option key={id} value={id}>
                  {id}
                </option>
              ))}
            </select>
          </label>
        </>
      )}
    </section>
  );
}
