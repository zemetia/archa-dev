import type { Clip, EffectKind, ParamSpec, ParamValue, VideoSpec } from '@archa/bindings';
import effectsData from '@video-data/effects.json';
import { isEasingId } from '../easing';
import { effectInfo } from '../effects/catalog';
import { MAX_VOLUME, parsePropertyKey } from './keys';

/** Tolerance for matching an existing keyframe by time (seconds). */
export const MATCH_EPS = 1e-3;
/** Tolerance for boundary time checks (seconds). */
export const TIME_EPS = 1e-6;
/** Minimum spacing between two consecutive keyframes on one property (seconds). */
export const STRICT_ORDER_EPS = 1e-4;
/** Maximum gap/overlap for two clips to be considered adjacent for a transition (seconds). */
export const ADJACENT_EPS = 0.02;
/** Maximum number of keyframes allowed on one property. */
export const MAX_KEYFRAMES_PER_PROPERTY: number = effectsData.keyframeLimits.perProperty;

const HEX_COLOR_RE = /^#[0-9a-f]{6}$/i;

export type PropertySpec =
  | { readonly kind: 'layout'; readonly name: string }
  | { readonly kind: 'color' }
  | { readonly kind: 'volume' }
  | { readonly kind: 'shotParam'; readonly param: ParamSpec }
  | { readonly kind: 'effectParam'; readonly min: number; readonly max: number };

export interface ClipLocation {
  readonly trackIndex: number;
  readonly clipIndex: number;
  readonly clip: Clip;
}

export function isHexColor(value: string): boolean {
  return HEX_COLOR_RE.test(value);
}

export function isValidEasingOrEmpty(easing: string): boolean {
  return easing === '' || isEasingId(easing);
}

export function isTextEffect(kind: EffectKind): boolean {
  return kind === 'textIn' || kind === 'textOut';
}

export function findClipLocation(spec: VideoSpec, clipId: string): ClipLocation | null {
  for (let trackIndex = 0; trackIndex < spec.tracks.length; trackIndex += 1) {
    const track = spec.tracks[trackIndex];
    if (!track) continue;
    const clipIndex = track.clips.findIndex((c) => c.id === clipId);
    const clip = clipIndex !== -1 ? track.clips[clipIndex] : undefined;
    if (clip) {
      return { trackIndex, clipIndex, clip };
    }
  }
  return null;
}

export function replaceClipAt(spec: VideoSpec, loc: ClipLocation, nextClip: Clip): VideoSpec {
  if (nextClip === loc.clip) return spec;
  const tracks = spec.tracks.map((tr, ti) =>
    ti === loc.trackIndex
      ? { ...tr, clips: tr.clips.map((c, ci) => (ci === loc.clipIndex ? nextClip : c)) }
      : tr,
  );
  return { ...spec, tracks };
}

export function resolveProperty(spec: VideoSpec, clip: Clip, prop: string): PropertySpec | null {
  const parsed = parsePropertyKey(prop);
  if (!parsed) return null;
  if (parsed.kind === 'layout') {
    return { kind: 'layout', name: parsed.key };
  }
  if (parsed.kind === 'color') {
    return clip.kind === 'text' ? { kind: 'color' } : null;
  }
  if (parsed.kind === 'volume') {
    return clip.kind === 'audio' || clip.kind === 'video' ? { kind: 'volume' } : null;
  }
  if (parsed.kind === 'param') {
    if (clip.kind !== 'scene' || !clip.shotId) return null;
    const shot = spec.shots.find((s) => s.id === clip.shotId);
    const param = shot?.params.find((p) => p.key === parsed.key);
    return param ? { kind: 'shotParam', param } : null;
  }
  const fx = clip.effects?.find((e) => e.id === parsed.effectId);
  if (!fx) return null;
  const param = effectInfo(fx.kind).params.find((p) => p.key === parsed.param);
  return param ? { kind: 'effectParam', min: param.min, max: param.max } : null;
}

export function isValidKeyframeValue(pspec: PropertySpec, value: ParamValue): boolean {
  switch (pspec.kind) {
    case 'layout': {
      if (typeof value !== 'number' || !Number.isFinite(value)) return false;
      if (pspec.name === 'opacity') return value >= 0 && value <= 1;
      if (pspec.name === 'scale') return value > 0;
      return true;
    }
    case 'volume':
      return (
        typeof value === 'number' && Number.isFinite(value) && value >= 0 && value <= MAX_VOLUME
      );
    case 'color':
      return typeof value === 'string' && isHexColor(value);
    case 'shotParam': {
      if (typeof pspec.param.value === 'number') {
        if (typeof value !== 'number' || !Number.isFinite(value)) return false;
        if (pspec.param.min !== undefined && value < pspec.param.min) return false;
        if (pspec.param.max !== undefined && value > pspec.param.max) return false;
        return true;
      }
      return typeof value === 'string' && isHexColor(value);
    }
    case 'effectParam':
      return (
        typeof value === 'number' &&
        Number.isFinite(value) &&
        value >= pspec.min &&
        value <= pspec.max
      );
  }
}

export function isStrictlyOrdered(kfs: readonly { readonly t: number }[]): boolean {
  for (let i = 1; i < kfs.length; i += 1) {
    const prev = kfs[i - 1];
    const curr = kfs[i];
    if (prev && curr && curr.t - prev.t <= STRICT_ORDER_EPS) {
      return false;
    }
  }
  return true;
}

export function withKeyframes(
  clip: Clip,
  keyframes: Record<
    string,
    Clip['keyframes'] extends undefined ? never : NonNullable<Clip['keyframes']>[string]
  >,
): Clip {
  if (Object.keys(keyframes).length === 0) {
    const { keyframes: _removed, ...rest } = clip;
    return rest;
  }
  return { ...clip, keyframes };
}
