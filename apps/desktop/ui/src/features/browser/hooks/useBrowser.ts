import { useCallback, useEffect, useState } from 'react';
import { browserApi } from '../api/browserApi';
import { useBrowserStore } from '../state/browserStore';

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The browser panel: where the page is, the address bar, and the menu that must not be hidden by the native view. */
export function useBrowser() {
  const { status, setStatus } = useBrowserStore();
  const [url, setUrl] = useState('https://example.com');
  const [error, setError] = useState<string | null>(null);
  /** A still of the native view, shown while an overlay (menu, dialog) covers its area. */
  const [still, setStill] = useState<string | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);

  useEffect(() => {
    browserApi
      .state()
      .then(setStatus)
      .catch((e: unknown) => setStatus({ error: message(e) }));
  }, [setStatus]);

  const go = useCallback(async () => {
    setError(null);
    try {
      await browserApi.navigate(url);
    } catch (e) {
      setError(message(e));
    }
  }, [url]);

  /** Airspace workaround: take a still, hide the native view, let React draw the menu over the still. */
  const openMenu = useCallback(async () => {
    try {
      setStill(await browserApi.snapshot());
    } catch {
      setStill(null);
    }
    setMenuOpen(true);
  }, []);

  const closeMenu = useCallback(() => {
    setMenuOpen(false);
    setStill(null);
  }, []);

  return { status, url, setUrl, go, error, still, menuOpen, openMenu, closeMenu };
}
