import type { VideoSpec } from '@archa/bindings';
import { useEffect, useRef } from 'react';
import { readLibraryFile } from '../api/videoApi';
import { needsResync, planPreviewAudio } from '../engine/audio/preview';

interface Voice {
  element: HTMLAudioElement;
  url: string;
  ready: boolean;
}

function mimeFor(path: string): string {
  const lower = path.toLowerCase();
  if (lower.endsWith('.wav')) return 'audio/wav';
  if (lower.endsWith('.ogg')) return 'audio/ogg';
  if (lower.endsWith('.m4a') || lower.endsWith('.aac')) return 'audio/mp4';
  if (lower.endsWith('.flac')) return 'audio/flac';
  if (lower.endsWith('.mp4') || lower.endsWith('.m4v')) return 'video/mp4';
  if (lower.endsWith('.webm')) return 'video/webm';
  if (lower.endsWith('.mov')) return 'video/quicktime';
  return 'audio/mpeg';
}

function voiceKey(plan: { clipId: string; assetPath: string }): string {
  return `${plan.clipId}\u0000${plan.assetPath}`;
}

/**
 * Plays the sounds of the timeline in step with the playhead: one `<audio>` element per clip, started, corrected when it
 * drifts (`MAX_DRIFT`) and stopped from the pure plan `planPreviewAudio`. Silent while scrubbing or paused. The preview
 * is best effort (browser timing); the export is the reference.
 */
export function useAudioPreview(spec: VideoSpec | null, playhead: number, playing: boolean): void {
  const voices = useRef(new Map<string, Voice>());
  const loading = useRef(new Set<string>());

  useEffect(() => {
    const map = voices.current;
    const pending = loading.current;
    if (!spec || !playing) {
      for (const voice of map.values()) voice.element.pause();
      return;
    }
    const wanted = planPreviewAudio(spec, playhead);
    // Keyed by clip and file: clip ids are reused (another project, a deleted clip) and must not play the old sound.
    const wantedKeys = new Set(wanted.map(voiceKey));
    for (const [key, voice] of map) {
      if (!wantedKeys.has(key)) voice.element.pause();
    }
    for (const plan of wanted) {
      const key = voiceKey(plan);
      const have = map.get(key);
      if (!have) {
        if (pending.has(key)) continue;
        pending.add(key);
        void readLibraryFile(plan.assetPath)
          .then((bytes) => {
            const url = URL.createObjectURL(new Blob([bytes], { type: mimeFor(plan.assetPath) }));
            const element = new Audio(url);
            element.preload = 'auto';
            map.set(key, { element, url, ready: true });
          })
          .catch(() => {
            // A sound that cannot be read stays silent in the preview; the export reports it.
          })
          .finally(() => pending.delete(key));
        continue;
      }
      have.element.volume = Math.max(0, Math.min(1, plan.gain));
      if (have.element.paused) {
        have.element.currentTime = plan.sourceT;
        void have.element.play().catch(() => undefined);
      } else if (needsResync(have.element.currentTime, plan)) {
        have.element.currentTime = plan.sourceT;
      }
    }
  }, [spec, playhead, playing]);

  useEffect(() => {
    const map = voices.current;
    return () => {
      for (const voice of map.values()) {
        voice.element.pause();
        URL.revokeObjectURL(voice.url);
      }
      map.clear();
    };
  }, []);
}
