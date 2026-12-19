import { create } from 'zustand';
import type { ExportFormat, QualityPreset } from '@archa/bindings';

interface ExportState {
  format: ExportFormat;
  quality: QualityPreset;
  setFormat: (f: ExportFormat) => void;
  setQuality: (q: QualityPreset) => void;
}

export const useExportStore = create<ExportState>((set) => ({
  format: 'pdf',
  quality: 'standard',
  setFormat: (format) => set({ format }),
  setQuality: (quality) => set({ quality }),
}));
