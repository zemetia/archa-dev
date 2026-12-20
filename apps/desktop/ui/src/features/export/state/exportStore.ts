import type { ExportFormat, ExportProgress, QualityPreset } from '@archa/bindings';
import { create } from 'zustand';

export type ExportStatus = 'idle' | 'running' | 'done' | 'error';

interface ExportState {
  format: ExportFormat;
  quality: QualityPreset;
  status: ExportStatus;
  progress: ExportProgress | null;
  /** Text of the toast shown when a run ends. */
  message: string | null;
  setFormat: (f: ExportFormat) => void;
  setQuality: (q: QualityPreset) => void;
  start: () => void;
  setProgress: (p: ExportProgress) => void;
  finish: (status: 'done' | 'error', message: string) => void;
}

export const useExportStore = create<ExportState>((set) => ({
  format: 'pdf',
  quality: 'standard',
  status: 'idle',
  progress: null,
  message: null,
  setFormat: (format) => set({ format }),
  setQuality: (quality) => set({ quality }),
  start: () => set({ status: 'running', progress: null, message: null }),
  setProgress: (progress) => set({ progress }),
  finish: (status, message) => set({ status, message }),
}));
