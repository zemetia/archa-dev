import { useEffect } from 'react';
import { getVideoSnapshot, onVideoChanged } from '../api/videoApi';
import { useStudioStore } from '../state/studioStore';

/**
 * Listens for external video changes (e.g. from the AI agent), reloads the active
 * project when its id matches, and always notifies `onListChanged`.
 */
export function useVideoSync(onListChanged: () => void): void {
  useEffect(() => {
    const unsubscribe = onVideoChanged(({ id }) => {
      onListChanged();
      const activeId = useStudioStore.getState().project?.spec.id;
      if (activeId !== id) return;
      void getVideoSnapshot(id).then(
        ({ project, revision }) => {
          if (useStudioStore.getState().project?.spec.id === id) {
            useStudioStore.getState().applyExternal(project, revision);
          }
        },
        () => {
          // Keep current state if the external update cannot be fetched right now.
        },
      );
    });
    return unsubscribe;
  }, [onListChanged]);
}
