import { useCallback, useEffect } from 'react';
import { exportApi } from '../api/exportApi';
import { useExportStore } from '../state/exportStore';

/** Live view of every export job. Mount it once, where it is always visible (the toast stack). */
export function useExportJobs() {
  const { jobs, setProgress, dismissJob } = useExportStore();
  useEffect(() => exportApi.onProgress(setProgress), [setProgress]);
  const cancel = useCallback(
    (jobId: string) => void exportApi.cancel(jobId).catch(() => false),
    [],
  );
  return { jobs, cancel, dismiss: dismissJob };
}
