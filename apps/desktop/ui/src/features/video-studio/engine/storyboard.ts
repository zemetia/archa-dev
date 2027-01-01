import type { Clip, ClipKind, Shot, VideoSpec } from '@archa/bindings';

/** One line of the storyboard: a clip as the person reads it, in time order. */
export interface StoryItem {
  readonly clipId: string;
  readonly kind: ClipKind;
  readonly title: string;
  /** The shot's camera preset (scene clips), the file name (media) or the words (text). */
  readonly detail: string;
  /** What the shot shows (scene clips). */
  readonly description: string;
  readonly start: number;
  readonly duration: number;
  readonly trackName: string;
  readonly hiddenTrack: boolean;
  /** Kinds of the effects on the clip, in order. */
  readonly effects: readonly string[];
  /** Number of keyframes over every property. */
  readonly keyframes: number;
  /** Kind of the transition that ends in this clip, if any. */
  readonly transitionIn: string | null;
}

export interface Storyboard {
  readonly items: readonly StoryItem[];
  /** Shots no clip plays (their scene is kept but not in the video). */
  readonly unusedShots: readonly Shot[];
}

function fileName(path: string): string {
  return path.split('/').pop() ?? path;
}

function describe(
  clip: Clip,
  shot: Shot | undefined,
): Pick<StoryItem, 'title' | 'detail' | 'description'> {
  if (clip.kind === 'scene' && shot) {
    return {
      title: shot.title || clip.name,
      detail: shot.camera.preset,
      description: shot.description,
    };
  }
  if (clip.kind === 'text') {
    const words = clip.text?.content ?? '';
    return { title: clip.name || 'Text', detail: words, description: '' };
  }
  return {
    title: clip.name || (clip.assetPath ? fileName(clip.assetPath) : clip.kind),
    detail: clip.assetPath ? fileName(clip.assetPath) : '',
    description: '',
  };
}

/** The storyboard of a project: every clip in time order (then track order) with what it shows and does. */
export function buildStoryboard(spec: VideoSpec): Storyboard {
  const shots = new Map(spec.shots.map((s) => [s.id, s]));
  const transitionInto = new Map((spec.transitions ?? []).map((t) => [t.to, t.kind]));
  const items: StoryItem[] = [];
  const played = new Set<string>();
  spec.tracks.forEach((track, trackIndex) => {
    for (const clip of track.clips) {
      if (clip.shotId) played.add(clip.shotId);
      const text = describe(clip, clip.shotId ? shots.get(clip.shotId) : undefined);
      items.push({
        clipId: clip.id,
        kind: clip.kind,
        ...text,
        start: clip.start,
        duration: clip.duration,
        trackName: track.name || `Track ${trackIndex + 1}`,
        hiddenTrack: track.hidden,
        effects: (clip.effects ?? []).map((e) => e.kind),
        keyframes: Object.values(clip.keyframes ?? {}).reduce((n, list) => n + list.length, 0),
        transitionIn: transitionInto.get(clip.id) ?? null,
      });
    }
  });
  const order = new Map(spec.tracks.map((t, i) => [t.name, i]));
  items.sort(
    (a, b) => a.start - b.start || (order.get(a.trackName) ?? 0) - (order.get(b.trackName) ?? 0),
  );
  return { items, unusedShots: spec.shots.filter((s) => !played.has(s.id)) };
}
