import type {
  ExportDocumentRequest,
  ExportProgress,
  ExportWebsiteRequest,
  JobId,
} from '@archa/bindings';
import { getPlatform, PlatformError } from '@archa/platform';

export const exportApi = {
  saveDialog: (suggestedName: string) => getPlatform().files.saveDialog(suggestedName),
  pickFolder: (title: string) => getPlatform().files.pickFolder(title),
  document: (request: ExportDocumentRequest) => getPlatform().export.document(request),
  website: (request: ExportWebsiteRequest) => getPlatform().export.website(request),
  cancel: (jobId: JobId) => getPlatform().export.cancel(jobId),
  onProgress: (cb: (p: ExportProgress) => void) => getPlatform().export.onProgress(cb),
  /** True when the host rejected because the job was cancelled. */
  isCancelled: (e: unknown) => e instanceof PlatformError && e.code === 'cancelled',
};
