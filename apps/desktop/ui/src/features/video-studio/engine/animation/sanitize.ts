import type { Clip, Keyframe, Transition, VideoSpec } from '@archa/bindings';
import { TRANSITION_DURATION } from '../effects/catalog';
import { ADJACENT_EPS, resolveProperty, TIME_EPS, withKeyframes } from './validate';

function sanitizeClipKeyframes(spec: VideoSpec, clip: Clip): Clip {
  const keyframes = clip.keyframes;
  if (!keyframes) return clip;

  const duration = clip.duration;
  const nextMap: Record<string, Keyframe[]> = {};
  let changed = false;

  for (const [prop, kfs] of Object.entries(keyframes)) {
    if (resolveProperty(spec, clip, prop) === null) {
      changed = true;
      continue;
    }

    const nextList: Keyframe[] = [];
    let listChanged = false;
    for (const kf of kfs) {
      if (!Number.isFinite(kf.t) || kf.t < 0 || kf.t > duration + TIME_EPS) {
        listChanged = true;
        continue;
      }
      if (kf.t > duration) {
        nextList.push({ ...kf, t: duration });
        listChanged = true;
      } else {
        nextList.push(kf);
      }
    }

    if (nextList.length === 0) {
      changed = true;
      continue;
    }
    if (listChanged) {
      changed = true;
      nextMap[prop] = nextList;
    } else {
      nextMap[prop] = kfs;
    }
  }

  return changed ? withKeyframes(clip, nextMap) : clip;
}

/**
 * Mirrors Rust `animate::sanitize`: drops invalid/out-of-range keyframes (clamping
 * `duration < t <= duration + 1e-6`), drops keyframes for missing shot params or removed
 * effects, and drops or shrinks transitions whose clips are missing, separated or shorter
 * than the transition. Idempotent; returns the same `spec` reference when nothing changes.
 */
export function sanitizeAnimation(spec: VideoSpec): VideoSpec {
  let tracksChanged = false;
  const nextTracks = spec.tracks.map((track) => {
    let clipsChanged = false;
    const nextClips = track.clips.map((clip) => {
      const sanitized = sanitizeClipKeyframes(spec, clip);
      if (sanitized !== clip) clipsChanged = true;
      return sanitized;
    });
    if (!clipsChanged) return track;
    tracksChanged = true;
    return { ...track, clips: nextClips };
  });

  const transitions = spec.transitions;
  let nextTransitions = transitions;
  let transitionsChanged = false;

  if (transitions && transitions.length > 0) {
    const clipMap = new Map<string, { trackId: string; clip: Clip }>();
    for (const track of nextTracks) {
      for (const clip of track.clips) {
        clipMap.set(clip.id, { trackId: track.id, clip });
      }
    }

    const filtered: Transition[] = [];
    for (const tr of transitions) {
      const fromEntry = clipMap.get(tr.from);
      const toEntry = clipMap.get(tr.to);
      if (!fromEntry || !toEntry) {
        transitionsChanged = true;
        continue;
      }
      const fromEnd = fromEntry.clip.start + fromEntry.clip.duration;
      if (
        fromEntry.trackId !== toEntry.trackId ||
        Math.abs(fromEnd - toEntry.clip.start) > ADJACENT_EPS
      ) {
        transitionsChanged = true;
        continue;
      }
      const limit = Math.min(
        fromEntry.clip.duration,
        toEntry.clip.duration,
        TRANSITION_DURATION.max,
      );
      if (limit < TRANSITION_DURATION.min - TIME_EPS) {
        transitionsChanged = true;
        continue;
      }
      const nextDuration = Math.min(tr.duration, limit);
      if (!Number.isFinite(nextDuration) || nextDuration < TRANSITION_DURATION.min - TIME_EPS) {
        transitionsChanged = true;
        continue;
      }
      if (nextDuration !== tr.duration) {
        transitionsChanged = true;
        filtered.push({ ...tr, duration: nextDuration });
      } else {
        filtered.push(tr);
      }
    }

    if (transitionsChanged) {
      nextTransitions = filtered;
    }
  }

  if (!tracksChanged && !transitionsChanged) return spec;

  const base: VideoSpec = tracksChanged ? { ...spec, tracks: nextTracks } : { ...spec };
  if (transitionsChanged) {
    if (!nextTransitions || nextTransitions.length === 0) {
      const { transitions: _removed, ...rest } = base;
      return rest;
    }
    return { ...base, transitions: nextTransitions };
  }
  return base;
}
