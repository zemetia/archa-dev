import { useStudioStore } from './studioStore';

/** Ctrl+S / the Save button of the studio: writes the open video project through `video_save` (never a `.archa` file). */
export function saveVideoProject(): Promise<void> {
  return useStudioStore.getState().saveNow();
}
