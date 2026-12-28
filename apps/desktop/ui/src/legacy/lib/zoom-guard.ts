/** Hidden diagnostics: `localStorage['archa.diag'] = '1'` logs every ctrl+wheel (trackpad pinch) event to the console. */
const diagEnabled = (): boolean => {
  try {
    return localStorage.getItem('archa.diag') === '1';
  } catch {
    return false;
  }
};

/**
 * A trackpad pinch reaches the page as a `wheel` event with `ctrlKey` set. If nothing cancels it the web view zooms the
 * whole UI (toolbars, panels) instead of the canvas. The canvas handles it itself; this stops it everywhere else.
 */
export function installBrowserZoomGuard(target: Window = window): () => void {
  const onWheel = (e: WheelEvent) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    if (diagEnabled()) {
      console.info('[archa-diag] ctrl+wheel', {
        dy: e.deltaY,
        mode: e.deltaMode,
        target: (e.target as Element | null)?.tagName,
      });
    }
  };
  target.addEventListener('wheel', onWheel, { passive: false });
  return () => target.removeEventListener('wheel', onWheel);
}
