import type { Clip, ClipEffect, EffectKind, Keyframe, VideoSpec } from '@archa/bindings';
import { defaultEffectParams, effectInfo, TEXT_VARIANTS } from '../effects/catalog';
import {
  findClipLocation,
  isTextEffect,
  isValidEasingOrEmpty,
  replaceClipAt,
  withKeyframes,
} from './validate';

function uniqueEffectId(existing: readonly ClipEffect[], kind: EffectKind): string {
  const prefix = `fx-${kind}`;
  const used = new Set(existing.map((e) => e.id));
  for (let n = 1; n <= 1_000_000; n += 1) {
    const id = `${prefix}-${n}`;
    if (!used.has(id)) return id;
  }
  return prefix;
}

function withEffects(clip: Clip, effects: ClipEffect[]): Clip {
  if (effects.length === 0) {
    const { effects: _removed, ...rest } = clip;
    return rest;
  }
  return { ...clip, effects };
}

/**
 * Appends a new effect with catalogue defaults and returns `{ spec, effectId }` (`fx-<kind>-<n>`).
 * Returns `{ spec, effectId: '' }` unchanged if the clip is missing or disallows `kind`.
 */
export function addEffect(
  spec: VideoSpec,
  clipId: string,
  kind: EffectKind,
): { spec: VideoSpec; effectId: string } {
  const loc = findClipLocation(spec, clipId);
  if (!loc) return { spec, effectId: '' };

  const info = effectInfo(kind);
  if (!info.clipKinds.includes(loc.clip.kind)) {
    return { spec, effectId: '' };
  }

  const existing = loc.clip.effects ?? [];
  const effectId = uniqueEffectId(existing, kind);
  const effect: ClipEffect = {
    id: effectId,
    kind,
    variant: info.variant ?? '',
    easing: '',
    params: defaultEffectParams(kind),
  };
  const nextClip = withEffects(loc.clip, [...existing, effect]);
  return { spec: replaceClipAt(spec, loc, nextClip), effectId };
}

/**
 * Removes an effect and all keyframes targeting `fx.<effectId>.*`.
 * Returns `spec` unchanged if the clip or effect does not exist.
 */
export function removeEffect(spec: VideoSpec, clipId: string, effectId: string): VideoSpec {
  const loc = findClipLocation(spec, clipId);
  if (!loc) return spec;
  const existing = loc.clip.effects;
  if (!existing?.some((e) => e.id === effectId)) return spec;

  const nextEffects = existing.filter((e) => e.id !== effectId);
  let nextClip = withEffects(loc.clip, nextEffects);

  const prefix = `fx.${effectId}.`;
  const keyframes = loc.clip.keyframes;
  if (keyframes) {
    const kept: Record<string, Keyframe[]> = {};
    let dropped = false;
    for (const [key, list] of Object.entries(keyframes)) {
      if (key.startsWith(prefix)) {
        dropped = true;
      } else {
        kept[key] = list;
      }
    }
    if (dropped) {
      nextClip = withKeyframes(nextClip, kept);
    }
  }

  return replaceClipAt(spec, loc, nextClip);
}

/**
 * Sets a numeric parameter on an effect. Returns `spec` unchanged if missing or out of range.
 */
export function setEffectParam(
  spec: VideoSpec,
  clipId: string,
  effectId: string,
  key: string,
  value: number,
): VideoSpec {
  const loc = findClipLocation(spec, clipId);
  if (!loc) return spec;
  const existing = loc.clip.effects;
  const fx = existing?.find((e) => e.id === effectId);
  if (!existing || !fx) return spec;

  const param = effectInfo(fx.kind).params.find((p) => p.key === key);
  if (!param || !Number.isFinite(value) || value < param.min || value > param.max) {
    return spec;
  }

  const nextEffects = existing.map((e) =>
    e.id === effectId ? { ...e, params: { ...e.params, [key]: value } } : e,
  );
  return replaceClipAt(spec, loc, { ...loc.clip, effects: nextEffects });
}

/**
 * Sets the variant of an effect (used by `textIn`/`textOut`).
 * Returns `spec` unchanged if missing or invalid for the effect kind.
 */
export function setEffectVariant(
  spec: VideoSpec,
  clipId: string,
  effectId: string,
  variant: string,
): VideoSpec {
  const loc = findClipLocation(spec, clipId);
  if (!loc) return spec;
  const existing = loc.clip.effects;
  const fx = existing?.find((e) => e.id === effectId);
  if (!existing || !fx) return spec;

  if (isTextEffect(fx.kind)) {
    if (variant !== '' && !TEXT_VARIANTS.includes(variant)) return spec;
  } else if (variant !== '') {
    return spec;
  }

  const nextEffects = existing.map((e) => (e.id === effectId ? { ...e, variant } : e));
  return replaceClipAt(spec, loc, { ...loc.clip, effects: nextEffects });
}

/**
 * Sets the easing curve of an effect (empty string means default `easeInOut`).
 * Returns `spec` unchanged if missing or unknown easing id.
 */
export function setEffectEasing(
  spec: VideoSpec,
  clipId: string,
  effectId: string,
  easing: string,
): VideoSpec {
  const loc = findClipLocation(spec, clipId);
  if (!loc) return spec;
  if (!isValidEasingOrEmpty(easing)) return spec;
  const existing = loc.clip.effects;
  const fx = existing?.find((e) => e.id === effectId);
  if (!existing || !fx) return spec;

  const nextEffects = existing.map((e) => (e.id === effectId ? { ...e, easing } : e));
  return replaceClipAt(spec, loc, { ...loc.clip, effects: nextEffects });
}
