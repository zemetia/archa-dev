import { useEffect } from 'react';
import { browserApi } from '../api/browserApi';
import { useBrowserStore } from '../state/browserStore';

export function useBrowser() {
  const { status, setStatus } = useBrowserStore();
  useEffect(() => {
    browserApi
      .state()
      .then(setStatus)
      .catch((e: unknown) => setStatus({ error: e instanceof Error ? e.message : String(e) }));
  }, [setStatus]);
  return { status };
}
