import type { Clip, ClipLayout, ParamValue, VideoSpec } from '@archa/bindings';
import { resolveClip } from '../animation/resolve';
import { activeLayers } from '../clips/query';
import { evaluateEffects } from '../effects/evaluate';
import { combineStyles, IDENTITY_STYLE, isIdentityStyle, type LayerStyle } from '../effects/style';
import { transitionsAt, transitionStyle } from '../effects/transitions';

export interface PlannedLayer {
  readonly clip: Clip;
  readonly trackIndex: number;
  /** Source time in seconds (like `Layer.localT`: `trimIn + (t - start)`, clamped). */
  readonly sourceT: number;
  /** Clip-relative time in seconds (clamped to `0..clip.duration`). */
  readonly clipT: number;
  readonly layout: ClipLayout;
  readonly textColor?: string;
  readonly params: Record<string, ParamValue>;
  readonly style: LayerStyle;
}

export interface FramePlan {
  readonly scenes: PlannedLayer[];
  readonly overlays: PlannedLayer[];
}

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.max(min, Math.min(max, value));
}

function buildPlannedLayer(
  clip: Clip,
  trackIndex: number,
  t: number,
  extraStyle: LayerStyle,
): PlannedLayer {
  const duration = Math.max(0, clip.duration);
  const clipT = clamp(t - clip.start, 0, duration);
  const sourceT = clamp(clip.trimIn + (t - clip.start), clip.trimIn, clip.trimIn + duration);
  const resolved = resolveClip(clip, clipT);
  const fxStyle = evaluateEffects(resolved, clipT, duration);
  const style = combineStyles(fxStyle, extraStyle);

  const base: PlannedLayer = {
    clip,
    trackIndex,
    sourceT,
    clipT,
    layout: resolved.layout,
    params: resolved.params,
    style,
  };
  return resolved.textColor !== undefined ? { ...base, textColor: resolved.textColor } : base;
}

function isDefaultLayout(layout: ClipLayout): boolean {
  return (
    layout.x === 0.5 &&
    layout.y === 0.5 &&
    layout.scale === 1 &&
    layout.rotation === 0 &&
    layout.opacity === 1
  );
}

/**
 * Pure frame planner combining active timeline layers, keyframed properties,
 * clip effects, and centred transitions at timeline time `t`.
 */
export function planFrame(spec: VideoSpec, t: number): FramePlan {
  const active = activeLayers(spec, t);
  const activeTransitions = transitionsAt(spec, t);

  const extraStyles = new Map<string, LayerStyle>();
  const addExtraStyle = (clipId: string, s: LayerStyle): void => {
    const prev = extraStyles.get(clipId) ?? IDENTITY_STYLE;
    extraStyles.set(clipId, combineStyles(prev, s));
  };

  // Collect all candidate clips (active + transition-extended clips).
  const candidateMap = new Map<string, { clip: Clip; trackIndex: number }>();
  for (const layer of active) {
    candidateMap.set(layer.clip.id, { clip: layer.clip, trackIndex: layer.trackIndex });
  }
  for (const tr of activeTransitions) {
    addExtraStyle(tr.from.clip.id, transitionStyle(tr, 'from'));
    addExtraStyle(tr.to.clip.id, transitionStyle(tr, 'to'));
    if (!candidateMap.has(tr.from.clip.id)) {
      candidateMap.set(tr.from.clip.id, {
        clip: tr.from.clip,
        trackIndex: tr.from.trackIndex,
      });
    }
    if (!candidateMap.has(tr.to.clip.id)) {
      candidateMap.set(tr.to.clip.id, {
        clip: tr.to.clip,
        trackIndex: tr.to.trackIndex,
      });
    }
  }

  const shotIds = new Set(spec.shots.map((s) => s.id));
  const hasValidShot = (clip: Clip): boolean =>
    clip.kind === 'scene' && Boolean(clip.shotId) && shotIds.has(clip.shotId ?? '');

  // Plan scenes: if an active transition involves valid scene clips, emit [from, to].
  const scenes: PlannedLayer[] = [];
  const sceneTransition = activeTransitions.find(
    (tr) => hasValidShot(tr.from.clip) && hasValidShot(tr.to.clip),
  );
  if (sceneTransition) {
    scenes.push(
      buildPlannedLayer(
        sceneTransition.from.clip,
        sceneTransition.from.trackIndex,
        t,
        extraStyles.get(sceneTransition.from.clip.id) ?? IDENTITY_STYLE,
      ),
    );
    scenes.push(
      buildPlannedLayer(
        sceneTransition.to.clip,
        sceneTransition.to.trackIndex,
        t,
        extraStyles.get(sceneTransition.to.clip.id) ?? IDENTITY_STYLE,
      ),
    );
  } else {
    // One scene is the base. Candidates include the scene of a transition to/from a non-scene clip: that scene is
    // held (last or first frame) for the half of the transition outside its own clip, so it must still be drawn.
    const base = [...candidateMap.values()]
      .filter((entry) => hasValidShot(entry.clip))
      .sort((a, b) => a.trackIndex - b.trackIndex || a.clip.start - b.clip.start)[0];
    if (base) {
      scenes.push(
        buildPlannedLayer(
          base.clip,
          base.trackIndex,
          t,
          extraStyles.get(base.clip.id) ?? IDENTITY_STYLE,
        ),
      );
    }
  }

  // Plan overlays: image/video/text ordered by track index bottom-first, then clip start time.
  const overlayCandidates = [...candidateMap.values()]
    .filter((entry) => entry.clip.kind !== 'scene' && entry.clip.kind !== 'audio')
    .sort((a, b) => a.trackIndex - b.trackIndex || a.clip.start - b.clip.start);

  const overlays = overlayCandidates.map((entry) =>
    buildPlannedLayer(
      entry.clip,
      entry.trackIndex,
      t,
      extraStyles.get(entry.clip.id) ?? IDENTITY_STYLE,
    ),
  );

  return { scenes, overlays };
}

/**
 * Returns `true` when a planned scene layer must be rendered into a snapshot
 * before compositing (multiple scenes, non-identity style, or non-default layout).
 */
export function sceneNeedsSnapshot(layer: PlannedLayer, all: FramePlan): boolean {
  return all.scenes.length > 1 || !isIdentityStyle(layer.style) || !isDefaultLayout(layer.layout);
}
