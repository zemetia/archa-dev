import type { ResolvedClip } from '../animation/resolve';
import { ease } from '../easing';
import { combineStyles, IDENTITY_STYLE, type LayerStyle } from './style';

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(1, value));
}

function lerp(a: number, b: number, p: number): number {
  return a + (b - a) * p;
}

function textVariantStyle(variant: string, p: number): LayerStyle {
  switch (variant) {
    case 'slideUp':
      return { ...IDENTITY_STYLE, opacity: p, offsetY: (1 - p) * 0.08 };
    case 'slideDown':
      return { ...IDENTITY_STYLE, opacity: p, offsetY: -(1 - p) * 0.08 };
    case 'pop':
      return { ...IDENTITY_STYLE, opacity: p, scale: 0.6 + 0.4 * p };
    case 'typewriter':
      return { ...IDENTITY_STYLE, textReveal: p };
    default:
      return { ...IDENTITY_STYLE, opacity: p };
  }
}

/**
 * Evaluates all resolved effects on a clip at clip-relative time `tc` within `duration`.
 */
export function evaluateEffects(resolved: ResolvedClip, tc: number, duration: number): LayerStyle {
  let result: LayerStyle = IDENTITY_STYLE;

  for (const { effect, params } of resolved.effects) {
    let next: LayerStyle = IDENTITY_STYLE;
    switch (effect.kind) {
      case 'fadeIn': {
        const d = params.duration ?? 0.5;
        const opacity = d > 0 ? clamp01(tc / d) : 1;
        next = { ...IDENTITY_STYLE, opacity };
        break;
      }
      case 'fadeOut': {
        const d = params.duration ?? 0.5;
        const opacity = d > 0 ? clamp01((duration - tc) / d) : 1;
        next = { ...IDENTITY_STYLE, opacity };
        break;
      }
      case 'blur': {
        next = { ...IDENTITY_STYLE, blur: params.amount ?? 0 };
        break;
      }
      case 'kenBurns': {
        const u = duration > 0 ? clamp01(tc / duration) : 0;
        const p = ease(effect.easing || 'easeInOut', u);
        next = {
          ...IDENTITY_STYLE,
          scale: lerp(params.scaleFrom ?? 1, params.scaleTo ?? 1.25, p),
          offsetX: lerp(params.panXFrom ?? 0, params.panXTo ?? 0.05, p),
          offsetY: lerp(params.panYFrom ?? 0, params.panYTo ?? 0, p),
        };
        break;
      }
      case 'colorGrade': {
        next = {
          ...IDENTITY_STYLE,
          brightness: params.brightness ?? 1,
          contrast: params.contrast ?? 1,
          saturation: params.saturation ?? 1,
        };
        break;
      }
      case 'textIn': {
        const d = params.duration ?? 0.6;
        const u = d > 0 ? clamp01(tc / d) : 1;
        const p = ease(effect.easing || 'easeInOut', u);
        next = textVariantStyle(effect.variant, p);
        break;
      }
      case 'textOut': {
        const d = params.duration ?? 0.6;
        const u = d > 0 ? clamp01((duration - tc) / d) : 1;
        const p = ease(effect.easing || 'easeInOut', u);
        next = textVariantStyle(effect.variant, p);
        break;
      }
    }
    result = combineStyles(result, next);
  }

  return result;
}
