import type { ParamSpec, Shot, VideoSpec } from '@archa/bindings';
import catalogue from '@video-data/camera-presets.json';
import { useMemo } from 'react';
import { listPresets } from '../engine/camera/index';
import {
  setCameraExtra,
  setFps,
  setParam,
  setShotCamera,
  setShotDuration,
} from '../engine/specEdit';

export interface PropertiesProps {
  spec: VideoSpec;
  shot: Shot | null;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec) => void;
}

interface ExtraRange {
  min: number;
  max: number;
  step: number;
}

const EXTRA_RANGES: Record<string, ExtraRange> = {
  degrees: { min: 0, max: 360, step: 1 },
  lift: { min: -3, max: 3, step: 0.05 },
  shake: { min: 0, max: 1, step: 0.01 },
  from: { min: 0, max: 1, step: 0.01 },
  to: { min: 0, max: 1, step: 0.01 },
  length: { min: 1, max: 20, step: 0.1 },
};

const FPS_OPTIONS = [24, 30, 60] as const;

function RangeRow({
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
  const display = Number.isInteger(step) ? String(Math.round(value)) : value.toFixed(2);
  return (
    <label className="flex flex-col gap-1">
      <div className="flex items-center justify-between text-[11px]">
        <span className="text-fg-muted">{label}</span>
        <span className="tabular-nums text-fg">
          {display}
          {suffix}
        </span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        aria-label={label}
        onChange={(e) => onChange(Number(e.target.value))}
        className="h-1.5 w-full cursor-pointer appearance-none rounded-lg bg-panel-3 accent-accent"
      />
    </label>
  );
}

function ParamControl({
  param,
  onChange,
}: {
  param: ParamSpec;
  onChange: (value: number | string) => void;
}) {
  if (typeof param.value === 'string') {
    const colorValue = /^#[0-9a-f]{6}$/i.test(param.value) ? param.value : '#ffffff';
    return (
      <label className="flex items-center justify-between gap-2 text-[11px]">
        <span className="truncate text-fg-muted">{param.label}</span>
        <div className="flex items-center gap-1.5">
          <span className="font-mono text-[10px] text-fg-muted">{param.value}</span>
          <input
            type="color"
            value={colorValue}
            aria-label={param.label}
            onChange={(e) => onChange(e.target.value)}
            className="h-6 w-8 cursor-pointer rounded border border-line bg-panel-2 p-0.5"
          />
        </div>
      </label>
    );
  }
  return (
    <RangeRow
      label={param.label}
      value={param.value}
      min={param.min ?? 0}
      max={param.max ?? 1}
      step={param.step ?? 0.01}
      onChange={onChange}
    />
  );
}

export function Properties({ spec, shot, onUpdateSpec }: PropertiesProps) {
  const presets = useMemo(() => listPresets(), []);
  const activePreset = useMemo(
    () => presets.find((p) => p.id === shot?.camera.preset),
    [presets, shot?.camera.preset],
  );
  const extraEntries = useMemo(() => {
    if (!shot) return [];
    const merged: Record<string, number> = {
      ...(activePreset?.extra ?? {}),
      ...shot.camera.extra,
    };
    return Object.entries(merged);
  }, [activePreset, shot]);

  return (
    <div className="flex flex-col gap-4 p-3 text-[12px]">
      <section className="flex flex-col gap-2 rounded-xl border border-line bg-panel p-3">
        <div className="text-[11px] font-semibold text-fg">Project</div>
        <label className="flex items-center justify-between gap-2 text-[11px]">
          <span className="text-fg-muted">Frame rate</span>
          <select
            value={spec.fps}
            aria-label="Frame rate"
            onChange={(e) => onUpdateSpec((s) => setFps(s, Number(e.target.value)))}
            className="h-7 rounded-lg border border-line bg-panel-2 px-2 text-[11px] text-fg outline-none focus:border-accent"
          >
            {FPS_OPTIONS.map((fps) => (
              <option key={fps} value={fps}>
                {fps} fps
              </option>
            ))}
          </select>
        </label>
      </section>

      {shot ? (
        <>
          <section className="flex flex-col gap-2.5 rounded-xl border border-line bg-panel p-3">
            <div className="truncate text-[11px] font-semibold text-fg">{shot.title}</div>
            <RangeRow
              label="Duration"
              value={shot.duration}
              min={0.5}
              max={30}
              step={0.1}
              suffix="s"
              onChange={(v) => onUpdateSpec((s) => setShotDuration(s, shot.id, v))}
            />
          </section>

          <section className="flex flex-col gap-2.5 rounded-xl border border-line bg-panel p-3">
            <div className="text-[11px] font-semibold text-fg">Camera</div>
            <label className="flex items-center justify-between gap-2 text-[11px]">
              <span className="text-fg-muted">Preset</span>
              <select
                value={shot.camera.preset}
                aria-label="Camera preset"
                onChange={(e) =>
                  onUpdateSpec((s) => setShotCamera(s, shot.id, { preset: e.target.value }))
                }
                className="h-7 max-w-[140px] rounded-lg border border-line bg-panel-2 px-2 text-[11px] text-fg outline-none focus:border-accent"
              >
                {presets.map((preset) => (
                  <option key={preset.id} value={preset.id}>
                    {preset.label}
                  </option>
                ))}
              </select>
            </label>
            <RangeRow
              label="Speed"
              value={shot.camera.speed}
              min={0.1}
              max={3}
              step={0.05}
              onChange={(v) => onUpdateSpec((s) => setShotCamera(s, shot.id, { speed: v }))}
            />
            <RangeRow
              label="Distance"
              value={shot.camera.distance}
              min={0.1}
              max={3}
              step={0.05}
              onChange={(v) => onUpdateSpec((s) => setShotCamera(s, shot.id, { distance: v }))}
            />
            <label className="flex items-center justify-between gap-2 text-[11px]">
              <span className="text-fg-muted">Easing</span>
              <select
                value={shot.camera.easing}
                aria-label="Camera easing"
                onChange={(e) =>
                  onUpdateSpec((s) => setShotCamera(s, shot.id, { easing: e.target.value }))
                }
                className="h-7 max-w-[140px] rounded-lg border border-line bg-panel-2 px-2 text-[11px] text-fg outline-none focus:border-accent"
              >
                {catalogue.easings.map((easingId) => (
                  <option key={easingId} value={easingId}>
                    {easingId}
                  </option>
                ))}
              </select>
            </label>
            {extraEntries.map(([key, value]) => {
              const range = EXTRA_RANGES[key] ?? { min: 0, max: 1, step: 0.01 };
              return (
                <RangeRow
                  key={key}
                  label={key}
                  value={value}
                  min={range.min}
                  max={range.max}
                  step={range.step}
                  onChange={(v) => onUpdateSpec((s) => setCameraExtra(s, shot.id, key, v))}
                />
              );
            })}
          </section>

          {shot.params.length > 0 && (
            <section className="flex flex-col gap-2.5 rounded-xl border border-line bg-panel p-3">
              <div className="text-[11px] font-semibold text-fg">Parameters</div>
              {shot.params.map((param) => (
                <ParamControl
                  key={param.key}
                  param={param}
                  onChange={(value) => onUpdateSpec((s) => setParam(s, shot.id, param.key, value))}
                />
              ))}
            </section>
          )}
        </>
      ) : (
        <div className="rounded-xl border border-line bg-panel p-3 text-[11px] text-fg-muted">
          Select a shot to edit its properties.
        </div>
      )}
    </div>
  );
}
