import type { AudioSegment, Clip, VideoSpec } from '@archa/bindings';
import { MAX_VOLUME, resolveClip } from '../animation';
import { evaluateEffects } from '../effects';
import { type Point, simplifyTo } from './simplify';

/** Matches `MAX_GAIN_POINTS` / `MAX_SEGMENTS` in `archa-video` (`encode/audio.rs`). */
export const MAX_GAIN_POINTS = 64;
export const MAX_SEGMENTS = 32;

/** The curve is sampled this often before it is simplified (seconds). */
const SAMPLE_STEP = 1 / 30;
/** A bend smaller than this (linear gain) is not worth a point. */
const CURVE_TOLERANCE = 0.01;

/** Does this clip make sound? (audio and video clips; a muted clip or one on a hidden track does not.) */
export function isAudible(clip: Clip): boolean {
  return (clip.kind === 'audio' || clip.kind === 'video') && !clip.muted && clip.duration > 0;
}

/** Gain of a clip at clip time `ct`: its level (keyframes included) times fade in / fade out. */
export function clipGain(clip: Clip, ct: number): number {
  const at = Math.max(0, Math.min(clip.duration, ct));
  const resolved = resolveClip(clip, at);
  const fade = evaluateEffects(resolved, at, clip.duration).opacity;
  return Math.max(0, Math.min(MAX_VOLUME, resolved.volume * fade));
}

/** The gain curve of a clip as `[clipTime, gain]` points, piecewise linear and as short as it can be. */
export function gainCurve(clip: Clip): [number, number][] {
  const count = Math.max(1, Math.ceil(clip.duration / SAMPLE_STEP));
  const samples: Point[] = [];
  for (let i = 0; i <= count; i += 1) {
    const ct = Math.min(clip.duration, i * SAMPLE_STEP);
    samples.push([ct, clipGain(clip, ct)]);
  }
  return simplifyTo(samples, CURVE_TOLERANCE, MAX_GAIN_POINTS).map(([t, g]) => [t, g]);
}

/** Every sound the export mixes, in timeline order. The files are library paths; Rust resolves them. */
export function planAudio(spec: VideoSpec): AudioSegment[] {
  const segments: AudioSegment[] = [];
  for (const track of spec.tracks) {
    if (track.hidden) continue;
    for (const clip of track.clips) {
      if (!isAudible(clip) || !clip.assetPath) continue;
      segments.push({
        path: clip.assetPath,
        start: clip.start,
        duration: clip.duration,
        trimIn: clip.trimIn,
        gain: gainCurve(clip),
      });
    }
  }
  segments.sort((a, b) => a.start - b.start);
  return segments.slice(0, MAX_SEGMENTS);
}
