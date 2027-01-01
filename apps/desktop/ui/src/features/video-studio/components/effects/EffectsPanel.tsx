import type { Clip, EffectKind, VideoSpec } from '@archa/bindings';
import { addEffect, type ResolvedEffect } from '../engineBridge';
import { EffectCard } from './EffectCard';
import { EffectPresets } from './EffectPresets';
import { OverlayPicker } from './OverlayPicker';

export interface EffectsPanelProps {
  clip: Clip;
  resolvedEffects: readonly ResolvedEffect[];
  tc: number;
  onSeek: (t: number) => void;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) => void;
}

export function EffectsPanel({
  clip,
  resolvedEffects,
  tc,
  onSeek,
  onUpdateSpec,
}: EffectsPanelProps) {
  const handleAdd = (kind: EffectKind) => {
    onUpdateSpec((spec) => addEffect(spec, clip.id, kind).spec);
  };

  return (
    <section className="flex flex-col gap-2.5 rounded-xl border border-line bg-panel p-3">
      <div className="text-[11px] font-semibold text-fg">Effects</div>
      <EffectPresets clipKind={clip.kind} onAdd={handleAdd} />
      {resolvedEffects.length > 0 && (
        <div className="flex flex-col gap-2">
          {resolvedEffects.map(({ effect, params }) => (
            <EffectCard
              key={effect.id}
              clip={clip}
              effect={effect}
              resolvedParams={params}
              tc={tc}
              onSeek={onSeek}
              onUpdateSpec={onUpdateSpec}
            />
          ))}
        </div>
      )}
      <OverlayPicker clip={clip} onUpdateSpec={onUpdateSpec} />
    </section>
  );
}
