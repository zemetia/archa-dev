import type { Clip, VideoSpec } from '@archa/bindings';
import { editValue, keyframeState, neighborKeyframeTime, toggleKeyframe } from '../engineBridge';
import { KeyframeToggle } from './KeyframeToggle';

export interface AnimatedColorRowProps {
  clip: Clip;
  property: string;
  label: string;
  value: string;
  tc: number;
  defaultEasing?: string;
  onSeek: (t: number) => void;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) => void;
}

export function AnimatedColorRow({
  clip,
  property,
  label,
  value,
  tc,
  defaultEasing = 'easeInOut',
  onSeek,
  onUpdateSpec,
}: AnimatedColorRowProps) {
  const state = keyframeState(clip, property, tc);
  const prevTime = neighborKeyframeTime(clip, property, tc, 'prev');
  const nextTime = neighborKeyframeTime(clip, property, tc, 'next');
  const safeHex = /^#[0-9a-f]{6}$/i.test(value) ? value : '#ffffff';

  return (
    <div className="flex items-center justify-between gap-2 text-[11px]">
      <div className="flex min-w-0 items-center gap-1.5">
        <KeyframeToggle
          label={label}
          state={state}
          prevTime={prevTime}
          nextTime={nextTime}
          onToggle={() => {
            onUpdateSpec((spec) =>
              toggleKeyframe(spec, clip.id, property, tc, safeHex, defaultEasing),
            );
          }}
          onJump={(t) => onSeek(clip.start + t)}
        />
        <span className="truncate text-fg-muted">{label}</span>
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        <span className="font-mono text-[10px] text-fg-muted">{safeHex}</span>
        <input
          type="color"
          value={safeHex}
          aria-label={label}
          onChange={(e) => {
            onUpdateSpec(
              (spec) => editValue(spec, clip.id, property, tc, e.target.value, defaultEasing),
              { coalesceKey: `clip:${clip.id}:${property}` },
            );
          }}
          className="h-6 w-8 cursor-pointer rounded border border-line bg-panel-2 p-0.5"
        />
      </div>
    </div>
  );
}
