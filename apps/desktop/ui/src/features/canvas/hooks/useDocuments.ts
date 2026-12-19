import { useCallback, useEffect } from 'react';
import { canvasApi } from '../api/canvasApi';
import { useCanvasStore } from '../state/canvasStore';

export function useDocuments() {
  const { documents, error, set } = useCanvasStore();
  const refresh = useCallback(async () => {
    try {
      set({ documents: await canvasApi.list(), error: null });
    } catch (e) {
      set({ error: e instanceof Error ? e.message : String(e) });
    }
  }, [set]);
  const create = useCallback(
    async (title: string) => {
      await canvasApi.create(title);
      await refresh();
    },
    [refresh],
  );
  useEffect(() => {
    void refresh();
  }, [refresh]);
  return { documents, error, create };
}
