import type { PlatformAdapter } from './adapter';
import { detectPlatform } from './detect';
import { createElectronAdapter } from './electron';
import { createTauriAdapter } from './tauri';
import { unsupportedAdapter } from './unsupported';

export * from './adapter';
export { detectPlatform } from './detect';
export { isRetryableError, PlatformError, UnsupportedError } from './errors';
export type {
  ArchaBridge,
  BrowserUiAction,
  CoreTransport,
  PdfExportArgs,
  PdfExportReply,
  PdfProgressEvent,
} from './legacy/bridge';

let current: PlatformAdapter | undefined;

/** The adapter for the host this UI is running in. Created once. */
export function getPlatform(): PlatformAdapter {
  if (current) return current;
  const kind = detectPlatform();
  current =
    kind === 'tauri'
      ? createTauriAdapter()
      : kind === 'electron'
        ? createElectronAdapter()
        : unsupportedAdapter('web');
  return current;
}

/** Test seam: replace the adapter (pass `undefined` to reset). */
export function setPlatform(adapter: PlatformAdapter | undefined): void {
  current = adapter;
}
