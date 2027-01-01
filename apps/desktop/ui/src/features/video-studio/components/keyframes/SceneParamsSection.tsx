import type { Clip, Shot, VideoSpec } from '@archa/bindings';
import { paramKey, type ResolvedClip } from '../engineBridge';
import { AnimatedColorRow } from './AnimatedColorRow';
import { AnimatedSliderRow } from './AnimatedSliderRow';

export interface SceneParamsSectionProps {
  clip: Clip;
  shot: Shot;
  resolved: ResolvedClip;
  tc: number;
  onSeek: (t: number) => void;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) => void;
}

export function SceneParamsSection({
  clip,
  shot,
  resolved,
  tc,
  onSeek,
  onUpdateSpec,
}: SceneParamsSectionProps) {
  if (shot.params.length === 0) return null;

  return (
    <section className="flex flex-col gap-2.5 rounded-xl border border-line bg-panel p-3">
      <div className="text-[11px] font-semibold text-fg">Scene params</div>
      {shot.params.map((param) => {
        const key = paramKey(param.key);
        const resolvedValue = resolved.params[param.key] ?? param.value;
        if (typeof resolvedValue === 'string') {
          return (
            <AnimatedColorRow
              key={param.key}
              clip={clip}
              property={key}
              label={param.label}
              value={resolvedValue}
              tc={tc}
              onSeek={onSeek}
              onUpdateSpec={onUpdateSpec}
            />
          );
        }
        return (
          <AnimatedSliderRow
            key={param.key}
            clip={clip}
            property={key}
            label={param.label}
            value={resolvedValue}
            tc={tc}
            min={param.min ?? 0}
            max={param.max ?? 1}
            step={param.step ?? 0.01}
            onSeek={onSeek}
            onUpdateSpec={onUpdateSpec}
          />
        );
      })}
    </section>
  );
}
