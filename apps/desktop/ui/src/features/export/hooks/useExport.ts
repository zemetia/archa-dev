import { useCallback } from 'react';
import { useSelectedDocumentId } from '../../canvas'; // another feature: public entry only
import { exportApi } from '../api/exportApi';
import { useExportStore } from '../state/exportStore';

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
const baseName = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** The export panel: choose format and quality, ask for a file name, start a job. */
export function useExport() {
  const documentId = useSelectedDocumentId();
  const { format, quality, error, setFormat, setQuality, setError, addJob, finishJob } =
    useExportStore();

  const run = useCallback(async () => {
    if (!documentId) return;
    let path: string | null;
    try {
      path = await exportApi.saveDialog(`export.${format}`);
    } catch (e) {
      setError(message(e));
      return;
    }
    if (!path) return; // the person closed the dialog
    const jobId = crypto.randomUUID();
    addJob(jobId, `${format.toUpperCase()} → ${baseName(path)}`);
    try {
      const out = await exportApi.document({
        id: documentId,
        format,
        quality,
        path,
        job_id: jobId,
      });
      finishJob(jobId, 'done', `Saved ${out.path} (${out.bytes} bytes)`);
    } catch (e) {
      finishJob(jobId, exportApi.isCancelled(e) ? 'cancelled' : 'error', message(e));
    }
  }, [documentId, format, quality, setError, addJob, finishJob]);

  return { format, quality, error, setFormat, setQuality, canRun: documentId !== null, run };
}
