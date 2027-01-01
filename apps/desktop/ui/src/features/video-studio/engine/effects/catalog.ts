import type { ClipKind, EffectKind, TransitionKind } from '@archa/bindings';
import effectsData from '@video-data/effects.json';

export interface EffectParamSpec {
  readonly key: string;
  readonly label: string;
  readonly min: number;
  readonly max: number;
  readonly step: number;
  readonly default: number;
}

export interface EffectInfo {
  readonly kind: EffectKind;
  readonly label: string;
  readonly clipKinds: readonly ClipKind[];
  readonly easing?: boolean;
  readonly variant?: string;
  readonly params: readonly EffectParamSpec[];
}

export interface TransitionOption {
  readonly kind: TransitionKind;
  readonly label: string;
}

export interface DurationRange {
  readonly min: number;
  readonly max: number;
  readonly default: number;
}

const EFFECTS = effectsData.effects as readonly EffectInfo[];

export const TRANSITION_OPTIONS: readonly TransitionOption[] =
  effectsData.transitions as readonly TransitionOption[];

export const TRANSITION_DURATION: DurationRange = effectsData.transitionDuration;

export const TEXT_VARIANTS: readonly string[] = effectsData.textVariants;

export function effectInfo(kind: EffectKind): EffectInfo {
  const found = EFFECTS.find((e) => e.kind === kind);
  if (!found) {
    throw new Error(`Unknown effect kind: ${kind}`);
  }
  return found;
}

export function effectsForClipKind(kind: ClipKind): EffectInfo[] {
  return EFFECTS.filter((e) => e.clipKinds.includes(kind));
}

export function defaultEffectParams(kind: EffectKind): Record<string, number> {
  const info = effectInfo(kind);
  const out: Record<string, number> = {};
  for (const param of info.params) {
    out[param.key] = param.default;
  }
  return out;
}
