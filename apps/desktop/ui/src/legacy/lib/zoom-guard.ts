/**
 * A trackpad pinch reaches the page as a `wheel` event with `ctrlKey` set. If nothing cancels it the web view zooms the
 * whole UI (toolbars, panels) instead of the canvas. The canvas handles it itself; this stops it everywhere else.
 */
export function installBrowserZoomGuard(target: Window = window): () => void {
  const onWheel = (e: WheelEvent) => {
    if (e.ctrlKey) e.preventDefault();
  };
  target.addEventListener('wheel', onWheel, { passive: false });
  return () => target.removeEventListener('wheel', onWheel);
}
