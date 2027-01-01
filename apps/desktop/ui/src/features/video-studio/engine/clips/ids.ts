import type { VideoSpec } from '@archa/bindings';

export function newId(prefix: string, used: ReadonlySet<string>): string {
  for (let n = 1; n <= Number.MAX_SAFE_INTEGER; n += 1) {
    const candidate = `${prefix}-${n}`;
    if (!used.has(candidate)) {
      return candidate;
    }
  }
  return `${prefix}-${Date.now()}`;
}

export function usedClipIds(spec: VideoSpec): Set<string> {
  const ids = new Set<string>();
  for (const track of spec.tracks) {
    for (const clip of track.clips) {
      ids.add(clip.id);
    }
  }
  return ids;
}

export function usedTrackIds(spec: VideoSpec): Set<string> {
  const ids = new Set<string>();
  for (const track of spec.tracks) {
    ids.add(track.id);
  }
  return ids;
}
