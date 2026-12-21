import { useCallback, useEffect, useRef } from 'react';
import { browserApi } from '../api/browserApi';

/**
 * Reserves a rectangle in the page for the native browser view and keeps the view on it: the view is a separate
 * native webview, so React only reports where the placeholder is (ResizeObserver, window resize, layout scroll).
 * `active` false (menu open, panel closed) hides the native view.
 */
export function useBrowserSlot(active: boolean) {
  const element = useRef<HTMLDivElement | null>(null);
  const frame = useRef(0);

  const report = useCallback(() => {
    cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(() => {
      const el = element.current;
      if (!el || !active) {
        browserApi.setBounds(null);
        return;
      }
      const r = el.getBoundingClientRect();
      browserApi.setBounds({ x: r.x, y: r.y, width: r.width, height: r.height });
    });
  }, [active]);

  const slotRef = useCallback(
    (el: HTMLDivElement | null) => {
      element.current = el;
      report();
    },
    [report],
  );

  useEffect(() => {
    report();
    const el = element.current;
    const observer = new ResizeObserver(report);
    if (el) observer.observe(el);
    window.addEventListener('resize', report);
    window.addEventListener('scroll', report, true);
    return () => {
      observer.disconnect();
      window.removeEventListener('resize', report);
      window.removeEventListener('scroll', report, true);
      cancelAnimationFrame(frame.current);
      browserApi.setBounds(null);
    };
  }, [report]);

  return slotRef;
}
