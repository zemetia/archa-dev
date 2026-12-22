import { useCallback, useEffect, useState } from 'react';
import { type BrowserViewState, browserApi } from '../api/browserApi';
import { useBrowserStore } from '../state/browserStore';

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The browser panel: tabs, navigation, address bar, and the menu that must not be hidden by the native view. */
export function useBrowser() {
  const { status, setStatus } = useBrowserStore();
  const [url, setUrl] = useState('https://example.com');
  const [error, setError] = useState<string | null>(null);
  const [capturing, setCapturing] = useState(false);
  const [captureNote, setCaptureNote] = useState<string | null>(null);
  const [view, setView] = useState<BrowserViewState>({
    tabs: [],
    activeId: null,
    agent: null,
    emulated: null,
  });
  /** A still of the native view, shown while an overlay (menu, dialog) covers its area. */
  const [still, setStill] = useState<string | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);

  useEffect(() => {
    browserApi
      .state()
      .then(setStatus)
      .catch((e: unknown) => setStatus({ error: message(e) }));
    return browserApi.onState((next) => {
      if (next && Array.isArray(next.tabs)) {
        setView(next);
        const active = next.tabs.find((t) => t.id === next.activeId);
        if (active?.url && active.url !== 'about:blank') setUrl(active.url);
      }
    });
  }, [setStatus]);

  const runUi = useCallback(async (action: string, arg?: string) => {
    setError(null);
    const err = await browserApi.ui(action, arg);
    if (err) setError(err);
  }, []);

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

  const capture = useCallback(async () => {
    setError(null);
    setCaptureNote(null);
    setCapturing(true);
    try {
      const out = await browserApi.importCapture({ url });
      setCaptureNote(`Captured ${out.texts} text, ${out.images} images → canvas`);
    } catch (e) {
      setError(message(e));
    } finally {
      setCapturing(false);
    }
  }, [url]);

  return {
    status,
    view,
    url,
    setUrl,
    go,
    runUi,
    capture,
    capturing,
    captureNote,
    error,
    still,
    menuOpen,
    openMenu,
    closeMenu,
  };
}
