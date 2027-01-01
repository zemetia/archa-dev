import type { ClipLayout } from '@archa/bindings';
import effectsData from '@video-data/effects.json';

export type LayoutKey = keyof ClipLayout;

export const LAYOUT_KEYS: readonly LayoutKey[] = effectsData.layoutProperties as LayoutKey[];
export const TEXT_KEYS: readonly string[] = effectsData.textProperties;
export const AUDIO_KEYS: readonly string[] = effectsData.audioProperties;
/** Highest sound level of a clip (mirrors `MAX_VOLUME` in `archa-video`). */
export const MAX_VOLUME = 2;

const LAYOUT_KEY_SET: ReadonlySet<string> = new Set(LAYOUT_KEYS);
const TEXT_KEY_SET: ReadonlySet<string> = new Set(TEXT_KEYS);
const AUDIO_KEY_SET: ReadonlySet<string> = new Set(AUDIO_KEYS);

export type ParsedPropertyKey =
  | { readonly kind: 'layout'; readonly key: LayoutKey }
  | { readonly kind: 'color' }
  | { readonly kind: 'volume' }
  | { readonly kind: 'param'; readonly key: string }
  | { readonly kind: 'fx'; readonly effectId: string; readonly param: string };

export function fxKey(effectId: string, param: string): string {
  return `fx.${effectId}.${param}`;
}

export function paramKey(key: string): string {
  return `param.${key}`;
}

export function parsePropertyKey(key: string): ParsedPropertyKey | null {
  if (LAYOUT_KEY_SET.has(key)) {
    return { kind: 'layout', key: key as LayoutKey };
  }
  if (TEXT_KEY_SET.has(key)) {
    return { kind: 'color' };
  }
  if (AUDIO_KEY_SET.has(key)) {
    return { kind: 'volume' };
  }
  if (key.startsWith('param.')) {
    const rest = key.slice('param.'.length);
    return rest.length > 0 ? { kind: 'param', key: rest } : null;
  }
  if (key.startsWith('fx.')) {
    const rest = key.slice('fx.'.length);
    const dot = rest.indexOf('.');
    if (dot <= 0 || dot >= rest.length - 1) return null;
    const effectId = rest.slice(0, dot);
    const param = rest.slice(dot + 1);
    return { kind: 'fx', effectId, param };
  }
  return null;
}
