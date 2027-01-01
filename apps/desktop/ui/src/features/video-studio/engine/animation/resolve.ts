import type { Clip, ClipEffect, ClipLayout, ParamValue } from '@archa/bindings';
import { effectInfo } from '../effects/catalog';
import { colorAt, numberAt, valueAt } from './interpolate';
import { fxKey, MAX_VOLUME, parsePropertyKey } from './keys';

export interface ResolvedEffect {
  readonly effect: ClipEffect;
  readonly params: Record<string, number>;
}

export interface ResolvedClip {
  readonly layout: ClipLayout;
  /** Sound level 0..2 (audio and video clips; 1 for the others). */
  readonly volume: number;
  readonly textColor?: string;
  readonly params: Record<string, ParamValue>;
  readonly effects: ResolvedEffect[];
}

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.max(min, Math.min(max, value));
}

/**
 * Resolves a clip's animated layout, text color, shot param overrides, and effect parameters
 * at clip-relative time `tc` (clamped to `[0, clip.duration]`).
 */
export function resolveClip(clip: Clip, tc: number): ResolvedClip {
  const duration = Number.isFinite(clip.duration) && clip.duration > 0 ? clip.duration : 0;
  const clampedTc = clamp(tc, 0, duration);
  const keyframes = clip.keyframes ?? {};

  const rawScale = numberAt(keyframes.scale ?? [], clampedTc, clip.layout.scale);
  const layout: ClipLayout = {
    x: numberAt(keyframes.x ?? [], clampedTc, clip.layout.x),
    y: numberAt(keyframes.y ?? [], clampedTc, clip.layout.y),
    scale: Number.isFinite(rawScale) && rawScale > 0 ? rawScale : 1e-4,
    rotation: numberAt(keyframes.rotation ?? [], clampedTc, clip.layout.rotation),
    opacity: clamp(numberAt(keyframes.opacity ?? [], clampedTc, clip.layout.opacity), 0, 1),
  };

  const volume = clamp(
    numberAt(keyframes.volume ?? [], clampedTc, clip.volume ?? 1),
    0,
    MAX_VOLUME,
  );

  const textColor = clip.text
    ? colorAt(keyframes.color ?? [], clampedTc, clip.text.color)
    : undefined;

  const params: Record<string, ParamValue> = {};
  for (const [key, list] of Object.entries(keyframes)) {
    if (!list || list.length === 0) continue;
    const parsed = parsePropertyKey(key);
    if (parsed?.kind !== 'param') continue;
    const first = list[0];
    if (!first) continue;
    params[parsed.key] = valueAt(list, clampedTc, first.value);
  }

  const effects: ResolvedEffect[] = (clip.effects ?? []).map((effect) => {
    const info = effectInfo(effect.kind);
    const resolvedParams: Record<string, number> = {};
    for (const spec of info.params) {
      let value = spec.default;
      const staticValue = effect.params[spec.key];
      if (typeof staticValue === 'number' && Number.isFinite(staticValue)) {
        value = staticValue;
      }
      const kfs = keyframes[fxKey(effect.id, spec.key)];
      if (kfs && kfs.length > 0) {
        value = numberAt(kfs, clampedTc, value);
      }
      resolvedParams[spec.key] = clamp(value, spec.min, spec.max);
    }
    return { effect, params: resolvedParams };
  });

  if (textColor !== undefined) {
    return { layout, volume, textColor, params, effects };
  }
  return { layout, volume, params, effects };
}
