import { useCallback, useEffect } from 'react';
import { useSelectedDocumentId } from '../../canvas'; // another feature: public entry only
import { slidesApi } from '../api/slidesApi';
import { useSlidesStore } from '../state/slidesStore';

/** Slides of the document selected in the canvas feature; reloads when documents change. */
export function useSlides() {
  const documentId = useSelectedDocumentId();
  const { slides, error, set } = useSlidesStore();
  const load = useCallback(async () => {
    if (!documentId) {
      set({ slides: [], error: null });
      return;
    }
    try {
      set({ slides: await slidesApi.load(documentId), error: null });
    } catch (e) {
      set({ slides: [], error: e instanceof Error ? e.message : String(e) });
    }
  }, [documentId, set]);
  useEffect(() => {
    void load();
    return slidesApi.onDocumentsChanged(() => void load());
  }, [load]);
  return { documentId, slides, error };
}
