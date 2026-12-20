import { useCallback, useEffect } from 'react';
import { canvasApi } from '../api/canvasApi';
import { useCanvasStore } from '../state/canvasStore';

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

export function useDocuments() {
  const { documents, error, selectedId, set } = useCanvasStore();
  const refresh = useCallback(async () => {
    try {
      set({ documents: await canvasApi.list(), error: null });
    } catch (e) {
      set({ error: message(e) });
    }
  }, [set]);
  const create = useCallback(
    async (title: string) => {
      try {
        await canvasApi.create(title); // the host answers with `document:changed`, which refreshes the list
      } catch (e) {
        set({ error: message(e) });
      }
    },
    [set],
  );
  const select = useCallback((id: string) => set({ selectedId: id }), [set]);
  useEffect(() => {
    void refresh();
    return canvasApi.onChanged(() => void refresh());
  }, [refresh]);
  return { documents, error, selectedId, create, select };
}
