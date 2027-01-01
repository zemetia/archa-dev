import type { Clip, Shot, VideoSpec } from '@archa/bindings';
import { Trash2 } from 'lucide-react';
import { type InputHTMLAttributes, useId, useState } from 'react';
import {
  addKeyframe,
  EASING_IDS,
  MATCH_EPS,
  removeKeyframe,
  setKeyframeEasing,
  useKeyframeSelectionStore,
} from '../engineBridge';
import { propertyLabel } from '../timeline/keyframeLaneMath';
import { moveSelectedKeyframe, parseField } from './keyframeInspectorLogic';

type NumberFieldProps = Omit<InputHTMLAttributes<HTMLInputElement>, 'value' | 'onChange'> & {
  value: number;
  onCommit: (n: number) => void;
};

/** A number input that only applies real numbers: while it is empty (being retyped) nothing changes, and
 * leaving it shows the value that is actually stored again. */
function NumberField({ value, onCommit, onBlur, ...rest }: NumberFieldProps) {
  const [draft, setDraft] = useState<string | null>(null);
  return (
    <input
      {...rest}
      type="number"
      value={draft ?? String(value)}
      onChange={(e) => {
        setDraft(e.target.value);
        const n = parseField(e.target.value);
        if (n !== null) onCommit(n);
      }}
      onBlur={(e) => {
        setDraft(null);
        onBlur?.(e);
      }}
    />
  );
}

export interface KeyframeInspectorProps {
  clip: Clip;
  shot: Shot | null;
  onSeek: (t: number) => void;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) => void;
}

export function KeyframeInspector({ clip, shot, onSeek, onUpdateSpec }: KeyframeInspectorProps) {
  const selected = useKeyframeSelectionStore((s) => s.selected);
  const select = useKeyframeSelectionStore((s) => s.select);
  const clear = useKeyframeSelectionStore((s) => s.clear);
  const timeId = useId();
  const valueId = useId();

  if (!selected || selected.clipId !== clip.id) return null;
  const list = clip.keyframes?.[selected.property];
  if (!list) return null;
  const kf = list.find((item) => Math.abs(item.t - selected.t) <= MATCH_EPS);
  if (!kf) return null;

  const label = propertyLabel(selected.property, clip, shot);

  const handleTimeChange = (typed: number) => {
    // The store applies the edit synchronously, so `movedTo` tells whether the move was accepted.
    let movedTo: number | null = null;
    onUpdateSpec(
      (spec) => {
        const moved = moveSelectedKeyframe(spec, clip, selected.property, kf.t, String(typed));
        if (!moved) return spec;
        movedTo = moved.t;
        return moved.spec;
      },
      { coalesceKey: `kf-time:${clip.id}:${selected.property}` },
    );
    // A refused move (another keyframe already sits there) keeps the selection on this keyframe.
    if (movedTo === null) return;
    select({ clipId: clip.id, property: selected.property, t: movedTo });
    onSeek(clip.start + movedTo);
  };

  const handleValueChange = (val: number | string) => {
    onUpdateSpec((spec) => addKeyframe(spec, clip.id, selected.property, kf.t, val, kf.easing), {
      coalesceKey: `kf-val:${clip.id}:${selected.property}:${kf.t.toFixed(3)}`,
    });
  };

  return (
    <section className="flex flex-col gap-2.5 rounded-xl border border-accent/40 bg-panel p-3">
      <div className="flex items-center justify-between gap-2">
        <div className="min-w-0">
          <div className="text-[11px] font-semibold text-fg">Keyframe</div>
          <div className="truncate text-[10px] text-fg-muted">{label}</div>
        </div>
        <button
          type="button"
          aria-label="Delete selected keyframe"
          title="Delete keyframe"
          onClick={() => {
            onUpdateSpec((spec) => removeKeyframe(spec, clip.id, selected.property, kf.t));
            clear();
          }}
          className="flex h-6 w-6 items-center justify-center rounded-md border border-line bg-panel-2 text-fg-muted transition-colors hover:bg-panel-3 hover:text-fg"
        >
          <Trash2 className="h-3.5 w-3.5" />
        </button>
      </div>

      <label htmlFor={timeId} className="flex items-center justify-between gap-2 text-[11px]">
        <span className="text-fg-muted">Time (s)</span>
        <NumberField
          min={0}
          max={clip.duration}
          step={0.01}
          value={Number(kf.t.toFixed(3))}
          id={timeId}
          aria-label="Keyframe time"
          onCommit={handleTimeChange}
          className="h-6 w-20 rounded border border-line bg-panel-2 px-1.5 text-right text-[11px] tabular-nums text-fg outline-none focus:border-accent"
        />
      </label>

      {typeof kf.value === 'number' ? (
        <label htmlFor={valueId} className="flex items-center justify-between gap-2 text-[11px]">
          <span className="text-fg-muted">Value</span>
          <NumberField
            step={0.01}
            value={Number(kf.value.toFixed(3))}
            id={valueId}
            aria-label="Keyframe value"
            onCommit={handleValueChange}
            className="h-6 w-20 rounded border border-line bg-panel-2 px-1.5 text-right text-[11px] tabular-nums text-fg outline-none focus:border-accent"
          />
        </label>
      ) : (
        <label className="flex items-center justify-between gap-2 text-[11px]">
          <span className="text-fg-muted">Value</span>
          <input
            type="color"
            value={/^#[0-9a-f]{6}$/i.test(kf.value) ? kf.value : '#ffffff'}
            aria-label="Keyframe color value"
            onChange={(e) => handleValueChange(e.target.value)}
            className="h-6 w-8 cursor-pointer rounded border border-line bg-panel-2 p-0.5"
          />
        </label>
      )}

      <label className="flex items-center justify-between gap-2 text-[11px]">
        <span className="text-fg-muted">Easing</span>
        <select
          value={kf.easing}
          aria-label="Keyframe easing"
          onChange={(e) => {
            onUpdateSpec((spec) =>
              setKeyframeEasing(spec, clip.id, selected.property, kf.t, e.target.value),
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
    </section>
  );
}
