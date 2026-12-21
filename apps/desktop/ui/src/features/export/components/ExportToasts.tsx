import { ProgressBar, Toast, ToastStack } from '@archa/ui-kit';
import { useExportJobs } from '../hooks/useExportJobs';
import type { ExportJobStatus, ExportJobView } from '../state/exportStore';

const tone = (s: ExportJobStatus) => (s === 'done' ? 'success' : s === 'error' ? 'error' : 'info');

const percent = (job: ExportJobView) =>
  job.progress && job.progress.total > 0 ? (job.progress.done / job.progress.total) * 100 : 0;

/** Bottom-right stack with one toast per export job: a progress bar and Cancel while running, the result after. */
export function ExportToasts() {
  const { jobs, cancel, dismiss } = useExportJobs();
  if (jobs.length === 0) return null;
  return (
    <ToastStack>
      {jobs.map((job) => (
        <Toast key={job.jobId} tone={tone(job.status)}>
          <div className="flex items-center justify-between gap-2">
            <span className="truncate font-medium">{job.label}</span>
            {job.status === 'running' ? (
              <button type="button" className="text-xs underline" onClick={() => cancel(job.jobId)}>
                Cancel
              </button>
            ) : (
              <button
                type="button"
                className="text-xs underline"
                onClick={() => dismiss(job.jobId)}
              >
                Dismiss
              </button>
            )}
          </div>
          {job.status === 'running' ? (
            <div className="mt-2">
              <ProgressBar value={percent(job)} label={job.label} />
              {job.progress && (
                <p className="mt-1 text-xs text-ink-muted">
                  {job.progress.phase} {job.progress.done}/{job.progress.total}
                </p>
              )}
            </div>
          ) : (
            <p className="mt-1 break-all text-xs">
              {job.status === 'cancelled' ? 'Cancelled' : job.message}
            </p>
          )}
        </Toast>
      ))}
    </ToastStack>
  );
}
