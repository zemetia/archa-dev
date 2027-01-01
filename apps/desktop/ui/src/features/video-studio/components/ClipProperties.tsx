import type { Clip, ClipLayout, TextStyle, VideoSpec } from '@archa/bindings';
import { updateClip } from '../engine/clips';

export interface ClipPropertiesProps {
  clip: Clip;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) => void;
}

const DEFAULT_TEXT: TextStyle = {
  content: 'Title',
  size: 0.08,
  color: '#ffffff',
  weight: 700,
};

function SliderNumberRow({
  label,
  value,
  min,
  max,
  step,
  suffix = '',
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  suffix?: string;
  onChange: (value: number) => void;
}) {
  const clamp = (n: number) => {
    if (!Number.isFinite(n)) return value;
    return Math.min(max, Math.max(min, n));
  };
  const formatted = Number.isInteger(step) ? String(Math.round(value)) : Number(value.toFixed(2));

  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center justify-between gap-2 text-[11px]">
        <span className="text-fg-muted">{label}</span>
        <div className="flex items-center gap-1">
          <input
            type="number"
            min={min}
            max={max}
            step={step}
            value={formatted}
            aria-label={`${label} value`}
            onChange={(e) => onChange(clamp(Number(e.target.value)))}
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
        onChange={(e) => onChange(clamp(Number(e.target.value)))}
        className="h-1.5 w-full cursor-pointer appearance-none rounded-lg bg-panel-3 accent-accent"
      />
    </div>
  );
}

export function ClipProperties({ clip, onUpdateSpec }: ClipPropertiesProps) {
  const hasLayout = clip.kind === 'image' || clip.kind === 'video' || clip.kind === 'text';
  const textStyle = clip.text ?? DEFAULT_TEXT;

  const setName = (name: string) => {
    onUpdateSpec((spec) => updateClip(spec, clip.id, { name }), {
      coalesceKey: `clip:${clip.id}:name`,
    });
  };

  const setLayoutField = <K extends keyof ClipLayout>(field: K, value: ClipLayout[K]) => {
    onUpdateSpec(
      (spec) => updateClip(spec, clip.id, { layout: { ...clip.layout, [field]: value } }),
      {
        coalesceKey: `clip:${clip.id}:${field}`,
      },
    );
  };

  const setTextField = <K extends keyof TextStyle>(field: K, value: TextStyle[K]) => {
    onUpdateSpec((spec) => updateClip(spec, clip.id, { text: { ...textStyle, [field]: value } }), {
      coalesceKey: `clip:${clip.id}:text:${field}`,
    });
  };

  return (
    <div className="flex flex-col gap-3 border-b border-line p-3 text-[12px]">
      <section className="flex flex-col gap-2.5 rounded-xl border border-line bg-panel p-3">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[11px] font-semibold uppercase tracking-wide text-fg-muted">
            Clip
          </span>
          <span className="rounded bg-panel-2 px-1.5 py-0.5 text-[10px] capitalize text-fg-muted">
            {clip.kind}
          </span>
        </div>

        <label className="flex flex-col gap-1 text-[11px]">
          <span className="text-fg-muted">Name</span>
          <input
            type="text"
            value={clip.name}
            aria-label="Clip name"
            onChange={(e) => setName(e.target.value)}
            className="h-7 rounded-lg border border-line bg-panel-2 px-2 text-[11px] text-fg outline-none focus:border-accent"
          />
        </label>

        <div className="grid grid-cols-2 gap-2 text-[11px]">
          <div className="rounded-lg border border-line bg-panel-2 px-2 py-1.5">
            <div className="text-[10px] text-fg-subtle">Start</div>
            <div className="font-medium tabular-nums text-fg">{clip.start.toFixed(2)}s</div>
          </div>
          <div className="rounded-lg border border-line bg-panel-2 px-2 py-1.5">
            <div className="text-[10px] text-fg-subtle">Duration</div>
            <div className="font-medium tabular-nums text-fg">{clip.duration.toFixed(2)}s</div>
          </div>
        </div>
      </section>

      {hasLayout && (
        <section className="flex flex-col gap-2.5 rounded-xl border border-line bg-panel p-3">
          <div className="text-[11px] font-semibold text-fg">Transform</div>
          <SliderNumberRow
            label="Position X"
            value={clip.layout.x}
            min={0}
            max={1}
            step={0.01}
            onChange={(v) => setLayoutField('x', v)}
          />
          <SliderNumberRow
            label="Position Y"
            value={clip.layout.y}
            min={0}
            max={1}
            step={0.01}
            onChange={(v) => setLayoutField('y', v)}
          />
          <SliderNumberRow
            label="Scale"
            value={clip.layout.scale}
            min={0.1}
            max={4}
            step={0.05}
            onChange={(v) => setLayoutField('scale', v)}
          />
          <SliderNumberRow
            label="Rotation"
            value={clip.layout.rotation}
            min={-180}
            max={180}
            step={1}
            suffix="°"
            onChange={(v) => setLayoutField('rotation', v)}
          />
          <SliderNumberRow
            label="Opacity"
            value={clip.layout.opacity}
            min={0}
            max={1}
            step={0.01}
            onChange={(v) => setLayoutField('opacity', v)}
          />
        </section>
      )}

      {clip.kind === 'text' && (
        <section className="flex flex-col gap-2.5 rounded-xl border border-line bg-panel p-3">
          <div className="text-[11px] font-semibold text-fg">Text</div>
          <label className="flex flex-col gap-1 text-[11px]">
            <span className="text-fg-muted">Content</span>
            <textarea
              rows={3}
              value={textStyle.content}
              aria-label="Text content"
              onChange={(e) => setTextField('content', e.target.value)}
              className="resize-y rounded-lg border border-line bg-panel-2 px-2 py-1.5 text-[11px] text-fg outline-none focus:border-accent"
            />
          </label>
          <SliderNumberRow
            label="Size"
            value={textStyle.size}
            min={0.02}
            max={0.3}
            step={0.005}
            onChange={(v) => setTextField('size', v)}
          />
          <label className="flex items-center justify-between gap-2 text-[11px]">
            <span className="text-fg-muted">Colour</span>
            <div className="flex items-center gap-1.5">
              <span className="font-mono text-[10px] text-fg-muted">{textStyle.color}</span>
              <input
                type="color"
                value={/^#[0-9a-f]{6}$/i.test(textStyle.color) ? textStyle.color : '#ffffff'}
                aria-label="Text colour"
                onChange={(e) => setTextField('color', e.target.value)}
                className="h-6 w-8 cursor-pointer rounded border border-line bg-panel-2 p-0.5"
              />
            </div>
          </label>
          <label className="flex items-center justify-between gap-2 text-[11px]">
            <span className="text-fg-muted">Weight</span>
            <select
              value={textStyle.weight >= 600 ? 700 : 400}
              aria-label="Text weight"
              onChange={(e) => setTextField('weight', Number(e.target.value))}
              className="h-7 rounded-lg border border-line bg-panel-2 px-2 text-[11px] text-fg outline-none focus:border-accent"
            >
              <option value={400}>Regular</option>
              <option value={700}>Bold</option>
            </select>
          </label>
        </section>
      )}
    </div>
  );
}
