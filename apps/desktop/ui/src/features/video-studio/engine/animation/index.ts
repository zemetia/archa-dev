export {
  clampKeyframesToClip,
  editValue,
  type KeyframeState,
  keyframeState,
  neighborKeyframeTime,
  toggleKeyframe,
} from './authoring';
export {
  addEffect,
  addKeyframe,
  moveKeyframe,
  removeEffect,
  removeKeyframe,
  removeTransition,
  setEffectEasing,
  setEffectParam,
  setEffectVariant,
  setKeyframeEasing,
  setTransition,
} from './edit';
export { colorAt, numberAt, valueAt } from './interpolate';
export {
  AUDIO_KEYS,
  fxKey,
  LAYOUT_KEYS,
  MAX_VOLUME,
  type LayoutKey,
  type ParsedPropertyKey,
  paramKey,
  parsePropertyKey,
  TEXT_KEYS,
} from './keys';
export { type ResolvedClip, type ResolvedEffect, resolveClip } from './resolve';
export { sanitizeAnimation } from './sanitize';
export { ADJACENT_EPS, MATCH_EPS, TIME_EPS } from './validate';
