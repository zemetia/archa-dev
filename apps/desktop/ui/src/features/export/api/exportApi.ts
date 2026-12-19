import type { ExportFormat, Id, QualityPreset } from '@archa/bindings';
import { getPlatform } from '@archa/platform';

export const exportApi = {
  document: (id: Id, format: ExportFormat, quality: QualityPreset) =>
    getPlatform().export.document(id, format, quality),
};
