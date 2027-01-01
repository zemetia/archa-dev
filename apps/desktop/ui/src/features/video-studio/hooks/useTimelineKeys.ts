import { useEffect } from 'react';
import { ZOOM_STEP } from '../components/timeline/constants';
import { removeKeyframe } from '../engine/animation';
import { compositionDuration, duplicateClip, removeClip, splitAt } from '../engine/clips';
import { useKeyframeSelectionStore } from '../state/keyframeSelectionStore';
import { useStudioStore } from '../state/studioStore';
import { useTimelineViewStore } from '../state/timelineViewStore';

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT';
}

function isFocusedClip(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && Boolean(target.dataset.clipId);
}

/**
 * Keyboard shortcuts for the timeline.
 * Active only when a project is open and focus is not in an editable control.
 * Space is handled separately by `useSpaceToggle`.
 */
export function useTimelineKeys(enabled: boolean): void {
  useEffect(() => {
    if (!enabled) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (isEditableTarget(event.target)) return;
      const studio = useStudioStore.getState();
      const project = studio.project;
      if (!project) return;

      const mod = event.ctrlKey || event.metaKey;
      const key = event.key;
      const lower = key.toLowerCase();

      if (mod && lower === 'z') {
        event.preventDefault();
        if (event.shiftKey) {
          studio.redo();
        } else {
          studio.undo();
        }
        return;
      }

      if (mod && lower === 'y') {
        event.preventDefault();
        studio.redo();
        return;
      }

      if (mod && lower === 'd') {
        if (!studio.selectedClipId) return;
        event.preventDefault();
        const clipId = studio.selectedClipId;
        studio.updateSpec((spec) => duplicateClip(spec, clipId));
        return;
      }

      if (mod || event.altKey) return;

      if (lower === 's') {
        event.preventDefault();
        studio.updateSpec((spec) => splitAt(spec, studio.playhead, studio.selectedClipId));
        return;
      }

      if (key === 'Delete' || key === 'Backspace') {
        const kfSel = useKeyframeSelectionStore.getState().selected;
        if (kfSel) {
          event.preventDefault();
          studio.updateSpec((spec) => removeKeyframe(spec, kfSel.clipId, kfSel.property, kfSel.t));
          useKeyframeSelectionStore.getState().clear();
          return;
        }
        if (!studio.selectedClipId) return;
        event.preventDefault();
        const clipId = studio.selectedClipId;
        const ripple = event.shiftKey;
        studio.updateSpec((spec) => removeClip(spec, clipId, ripple));
        return;
      }

      if (lower === 'm') {
        event.preventDefault();
        useTimelineViewStore.getState().toggleSnap();
        return;
      }

      if (key === '+' || key === '=') {
        event.preventDefault();
        useTimelineViewStore.getState().zoomBy(ZOOM_STEP);
        return;
      }

      if (key === '-' || key === '_') {
        event.preventDefault();
        useTimelineViewStore.getState().zoomBy(1 / ZOOM_STEP);
        return;
      }

      if (key === 'Home') {
        event.preventDefault();
        studio.seek(0);
        return;
      }

      if (key === 'End') {
        event.preventDefault();
        studio.seek(compositionDuration(project.spec));
        return;
      }

      if ((key === 'ArrowLeft' || key === 'ArrowRight') && !isFocusedClip(event.target)) {
        event.preventDefault();
        const fps = Math.max(1, project.spec.fps);
        const step = event.shiftKey ? 1 : 1 / fps;
        const dir = key === 'ArrowRight' ? 1 : -1;
        studio.seek(studio.playhead + dir * step);
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [enabled]);
}
