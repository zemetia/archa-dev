import type { VideoSpec } from '@archa/bindings';
import { clipGain, isAudible } from './plan';

/** A sound that should be heard at one moment of the timeline. */
export interface PreviewVoice {
  readonly clipId: string;
  readonly assetPath: string;
  /** Where inside the file the playback head is (seconds). */
  readonly sourceT: number;
  /** 0..2; the browser can only play up to 1, the export has the full range. */
  readonly gain: number;
}

/** The sounds playing at timeline time `t`. Pure: the hook only keeps `<audio>` elements in line with this. */
export function planPreviewAudio(spec: VideoSpec, t: number): PreviewVoice[] {
  const voices: PreviewVoice[] = [];
  for (const track of spec.tracks) {
    if (track.hidden) continue;
    for (const clip of track.clips) {
      if (!isAudible(clip) || !clip.assetPath) continue;
      if (t < clip.start || t >= clip.start + clip.duration) continue;
      const ct = t - clip.start;
      voices.push({
        clipId: clip.id,
        assetPath: clip.assetPath,
        sourceT: clip.trimIn + ct,
        gain: clipGain(clip, ct),
      });
    }
  }
  return voices;
}

/** How far a playing element may drift from the timeline before it is pulled back (seconds). */
export const MAX_DRIFT = 0.25;

/** Should the element be moved to `voice.sourceT`? */
export function needsResync(elementTime: number, voice: PreviewVoice): boolean {
  return Math.abs(elementTime - voice.sourceT) > MAX_DRIFT;
}
