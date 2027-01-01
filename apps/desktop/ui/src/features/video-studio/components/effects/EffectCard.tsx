import type { Clip, ClipEffect, VideoSpec } from '@archa/bindings';
import { Trash2 } from 'lucide-react';
import {
  EASING_IDS,
  effectInfo,
  fxKey,
  removeEffect,
  setEffectEasing,
  setEffectVariant,
  TEXT_VARIANTS,
} from '../engineBridge';
import { AnimatedSliderRow } from '../keyframes/AnimatedSliderRow';

export interface EffectCardProps {
  clip: Clip;
  effect: ClipEffect;
  resolvedParams: Record<string, number>;
  tc: number;
  onSeek: (t: number) => void;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) => void;
}

export function EffectCard({
  clip,
  effect,
  resolvedParams,
  tc,
  onSeek,
  onUpdateSpec,
}: EffectCardProps) {
  const info = effectInfo(effect.kind);
  const isTextFx = effect.kind === 'textIn' || effect.kind === 'textOut';

  return (
    <div className="flex flex-col gap-2 rounded-lg border border-line bg-panel-2 p-2.5">
      <div className="flex items-center justify-between gap-2">
        <span className="truncate text-[11px] font-medium text-fg">{info.label}</span>
        <button
          type="button"
          aria-label={`Remove ${info.label}`}
          title={`Remove ${info.label}`}
          onClick={() => onUpdateSpec((spec) => removeEffect(spec, clip.id, effect.id))}
          className="flex h-5 w-5 items-center justify-center rounded text-fg-subtle transition-colors hover:bg-panel-3 hover:text-fg"
        >
          <Trash2 className="h-3 w-3" />
        </button>
      </div>

      {isTextFx && (
        <label className="flex items-center justify-between gap-2 text-[11px]">
          <span className="text-fg-muted">Variant</span>
          <select
            value={effect.variant || info.variant || TEXT_VARIANTS[0] || 'fade'}
            aria-label={`${info.label} variant`}
            onChange={(e) => {
              onUpdateSpec((spec) => setEffectVariant(spec, clip.id, effect.id, e.target.value));
            }}
            className="h-6 rounded border border-line bg-panel px-1.5 text-[11px] text-fg outline-none focus:border-accent"
          >
            {TEXT_VARIANTS.map((variant) => (
              <option key={variant} value={variant}>
                {variant}
              </option>
            ))}
          </select>
        </label>
      )}

      {info.easing && (
        <label className="flex items-center justify-between gap-2 text-[11px]">
          <span className="text-fg-muted">Easing</span>
          <select
            value={effect.easing || 'easeInOut'}
            aria-label={`${info.label} easing`}
            onChange={(e) => {
              onUpdateSpec((spec) => setEffectEasing(spec, clip.id, effect.id, e.target.value));
            }}
            className="h-6 rounded border border-line bg-panel px-1.5 text-[11px] text-fg outline-none focus:border-accent"
          >
            {EASING_IDS.map((id) => (
              <option key={id} value={id}>
                {id}
              </option>
            ))}
          </select>
        </label>
      )}

      {info.params.map((param) => {
        const value = resolvedParams[param.key] ?? effect.params[param.key] ?? param.default;
        return (
          <AnimatedSliderRow
            key={param.key}
            clip={clip}
            property={fxKey(effect.id, param.key)}
            label={param.label}
            value={value}
            tc={tc}
            min={param.min}
            max={param.max}
            step={param.step}
            onSeek={onSeek}
            onUpdateSpec={onUpdateSpec}
          />
        );
      })}
    </div>
  );
}
