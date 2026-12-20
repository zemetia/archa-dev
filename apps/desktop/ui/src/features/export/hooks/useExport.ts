import { useCallback, useEffect } from 'react';
import { useSelectedDocumentId } from '../../canvas'; // another feature: public entry only
import { exportApi } from '../api/exportApi';
import { useExportStore } from '../state/exportStore';

export function useExport() {
  const documentId = useSelectedDocumentId();
  const store = useExportStore();
  const { format, quality, start, setProgress, finish } = store;

  useEffect(() => exportApi.onProgress(setProgress), [setProgress]);

  const run = useCallback(async () => {
    if (!documentId) return;
    start();
    try {
      const bytes = await exportApi.document(documentId, format, quality);
      finish('done', `Exported ${format.toUpperCase()} (${bytes.length} bytes)`);
    } catch (e) {
      finish('error', e instanceof Error ? e.message : String(e));
    }
  }, [documentId, format, quality, start, finish]);

  return { ...store, canRun: documentId !== null && store.status !== 'running', run };
}
