import type { ExportFormat, ExportProgress, JobId, QualityPreset } from '@archa/bindings';
import { create } from 'zustand';

export type ExportJobStatus = 'running' | 'done' | 'error' | 'cancelled';

/** One export, shown as one toast in the bottom-right stack. Several can run at once. */
export interface ExportJobView {
  jobId: JobId;
  label: string;
  status: ExportJobStatus;
  progress: ExportProgress | null;
  message: string | null;
}

interface ExportState {
  format: ExportFormat;
  quality: QualityPreset;
  /** Problem before a job exists (for example the save dialog failed). */
  error: string | null;
  jobs: ExportJobView[];
  setFormat: (f: ExportFormat) => void;
  setQuality: (q: QualityPreset) => void;
  setError: (message: string | null) => void;
  addJob: (jobId: JobId, label: string) => void;
  setProgress: (p: ExportProgress) => void;
  finishJob: (jobId: JobId, status: Exclude<ExportJobStatus, 'running'>, message: string) => void;
  dismissJob: (jobId: JobId) => void;
}

/** A finished (or cancelled) export disappears on its own; a failed one stays until dismissed. */
export const AUTO_DISMISS_MS = 8000;

const patch = (jobs: ExportJobView[], jobId: JobId, change: Partial<ExportJobView>) =>
  jobs.map((j) => (j.jobId === jobId ? { ...j, ...change } : j));

export const useExportStore = create<ExportState>((set, get) => ({
  format: 'pdf',
  quality: 'standard',
  error: null,
  jobs: [],
  setFormat: (format) => set({ format }),
  setQuality: (quality) => set({ quality }),
  setError: (error) => set({ error }),
  addJob: (jobId, label) =>
    set((s) => ({
      error: null,
      jobs: [...s.jobs, { jobId, label, status: 'running', progress: null, message: null }],
    })),
  setProgress: (progress) => set((s) => ({ jobs: patch(s.jobs, progress.job_id, { progress }) })),
  finishJob: (jobId, status, message) => {
    set((s) => ({ jobs: patch(s.jobs, jobId, { status, message }) }));
    if (status !== 'error') {
      setTimeout(() => get().dismissJob(jobId), AUTO_DISMISS_MS);
    }
  },
  dismissJob: (jobId) => set((s) => ({ jobs: s.jobs.filter((j) => j.jobId !== jobId) })),
}));
