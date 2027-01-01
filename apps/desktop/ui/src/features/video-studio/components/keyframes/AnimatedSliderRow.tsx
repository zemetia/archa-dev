import type { Clip, VideoSpec } from '@archa/bindings';
import { editValue, keyframeState, neighborKeyframeTime, toggleKeyframe } from '../engineBridge';
import { SliderNumberRow } from '../SliderNumberRow';
import { KeyframeToggle } from './KeyframeToggle';

export interface AnimatedSliderRowProps {
  clip: Clip;
  property: string;
  label: string;
  value: number;
  tc: number;
  min: number;
  max: number;
  step: number;
  suffix?: string;
  defaultEasing?: string;
  onSeek: (t: number) => void;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) => void;
}

export function AnimatedSliderRow({
  clip,
  property,
  label,
  value,
  tc,
  min,
  max,
  step,
  suffix,
  defaultEasing = 'easeInOut',
  onSeek,
  onUpdateSpec,
}: AnimatedSliderRowProps) {
  const state = keyframeState(clip, property, tc);
  const prevTime = neighborKeyframeTime(clip, property, tc, 'prev');
  const nextTime = neighborKeyframeTime(clip, property, tc, 'next');

  return (
    <SliderNumberRow
      label={label}
      value={value}
      min={min}
      max={max}
      step={step}
      suffix={suffix}
      leading={
        <KeyframeToggle
          label={label}
          state={state}
          prevTime={prevTime}
          nextTime={nextTime}
          onToggle={() => {
            onUpdateSpec((spec) =>
              toggleKeyframe(spec, clip.id, property, tc, value, defaultEasing),
            );
          }}
          onJump={(t) => onSeek(clip.start + t)}
        />
      }
      onChange={(nextValue) => {
        onUpdateSpec((spec) => editValue(spec, clip.id, property, tc, nextValue, defaultEasing), {
          coalesceKey: `clip:${clip.id}:${property}`,
        });
      }}
    />
  );
}
