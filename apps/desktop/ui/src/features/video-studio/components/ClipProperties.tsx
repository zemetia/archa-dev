import type { Clip, Shot, TextStyle, VideoSpec } from '@archa/bindings';
import { useMemo } from 'react';
import { MAX_VOLUME, resolveClip } from '../engine/animation';
import { updateClip } from '../engine/clips';
import { EffectsPanel } from './effects/EffectsPanel';
import { AnimatedColorRow } from './keyframes/AnimatedColorRow';
import { AnimatedSliderRow } from './keyframes/AnimatedSliderRow';
import { KeyframeInspector } from './keyframes/KeyframeInspector';
import { SceneParamsSection } from './keyframes/SceneParamsSection';
import { SliderNumberRow } from './SliderNumberRow';
import { clipTimeFromPlayhead } from './timeline/keyframeLaneMath';
import { TransitionSection } from './transitions/TransitionSection';

export interface ClipPropertiesProps {
  spec: VideoSpec;
  clip: Clip;
  shot: Shot | null;
  playhead: number;
  onSeek: (t: number) => void;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) => void;
}

const DEFAULT_TEXT: TextStyle = {
  content: 'Title',
  size: 0.08,
  color: '#ffffff',
  weight: 700,
};

export function ClipProperties({
  spec,
  clip,
  shot,
  playhead,
  onSeek,
  onUpdateSpec,
}: ClipPropertiesProps) {
  const hasLayout = clip.kind !== 'audio';
  const textStyle = clip.text ?? DEFAULT_TEXT;
  const tc = clipTimeFromPlayhead(playhead, clip);
  const resolved = useMemo(() => resolveClip(clip, tc), [clip, tc]);

  const setName = (name: string) => {
    onUpdateSpec((s) => updateClip(s, clip.id, { name }), {
      coalesceKey: `clip:${clip.id}:name`,
    });
  };

  const setTextField = <K extends keyof TextStyle>(field: K, value: TextStyle[K]) => {
    onUpdateSpec((s) => updateClip(s, clip.id, { text: { ...textStyle, [field]: value } }), {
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

      <KeyframeInspector clip={clip} shot={shot} onSeek={onSeek} onUpdateSpec={onUpdateSpec} />

      {hasLayout && (
        <section className="flex flex-col gap-2.5 rounded-xl border border-line bg-panel p-3">
          <div className="text-[11px] font-semibold text-fg">Transform</div>
          <AnimatedSliderRow
            clip={clip}
            property="x"
            label="Position X"
            value={resolved.layout.x}
            tc={tc}
            min={0}
            max={1}
            step={0.01}
            onSeek={onSeek}
            onUpdateSpec={onUpdateSpec}
          />
          <AnimatedSliderRow
            clip={clip}
            property="y"
            label="Position Y"
            value={resolved.layout.y}
            tc={tc}
            min={0}
            max={1}
            step={0.01}
            onSeek={onSeek}
            onUpdateSpec={onUpdateSpec}
          />
          <AnimatedSliderRow
            clip={clip}
            property="scale"
            label="Scale"
            value={resolved.layout.scale}
            tc={tc}
            min={0.1}
            max={4}
            step={0.05}
            onSeek={onSeek}
            onUpdateSpec={onUpdateSpec}
          />
          <AnimatedSliderRow
            clip={clip}
            property="rotation"
            label="Rotation"
            value={resolved.layout.rotation}
            tc={tc}
            min={-180}
            max={180}
            step={1}
            suffix="°"
            onSeek={onSeek}
            onUpdateSpec={onUpdateSpec}
          />
          <AnimatedSliderRow
            clip={clip}
            property="opacity"
            label="Opacity"
            value={resolved.layout.opacity}
            tc={tc}
            min={0}
            max={1}
            step={0.01}
            onSeek={onSeek}
            onUpdateSpec={onUpdateSpec}
          />
        </section>
      )}

      {(clip.kind === 'audio' || clip.kind === 'video') && (
        <section className="flex flex-col gap-2.5 rounded-xl border border-line bg-panel p-3">
          <div className="text-[11px] font-semibold text-fg">Audio</div>
          <AnimatedSliderRow
            clip={clip}
            property="volume"
            label="Volume"
            value={resolved.volume}
            tc={tc}
            min={0}
            max={MAX_VOLUME}
            step={0.01}
            onSeek={onSeek}
            onUpdateSpec={onUpdateSpec}
          />
          <label className="flex items-center justify-between gap-2 text-[11px]">
            <span className="text-fg-muted">Mute this clip</span>
            <input
              type="checkbox"
              checked={clip.muted === true}
              aria-label="Mute clip"
              onChange={(e) =>
                onUpdateSpec((s) => updateClip(s, clip.id, { muted: e.target.checked }))
              }
            />
          </label>
          <p className="text-[10px] leading-snug text-fg-subtle">
            Fade in / out are in Effects. The export mixes every clip; the preview plays the sound
            in step with the playhead (up to 100% volume).
          </p>
        </section>
      )}

      {clip.kind === 'scene' && shot && (
        <SceneParamsSection
          clip={clip}
          shot={shot}
          resolved={resolved}
          tc={tc}
          onSeek={onSeek}
          onUpdateSpec={onUpdateSpec}
        />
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
          <AnimatedColorRow
            clip={clip}
            property="color"
            label="Colour"
            value={resolved.textColor ?? textStyle.color}
            tc={tc}
            onSeek={onSeek}
            onUpdateSpec={onUpdateSpec}
          />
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

      <EffectsPanel
        clip={clip}
        resolvedEffects={resolved.effects}
        tc={tc}
        onSeek={onSeek}
        onUpdateSpec={onUpdateSpec}
      />
      <TransitionSection spec={spec} clip={clip} onUpdateSpec={onUpdateSpec} />
    </div>
  );
}
