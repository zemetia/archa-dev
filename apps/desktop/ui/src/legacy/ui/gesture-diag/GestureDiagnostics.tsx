import { useEffect, useRef, useState } from 'react';
import { getPlatform } from '@archa/platform';
import { X } from 'lucide-react';
import { useStore } from '../../lib/store';
import {
  attachRecorder,
  buildReport,
  createEventLog,
  fmtValue,
  type DiagSnapshot,
} from './recorder';
import { useGestureDiag } from './store';

const SHOWN = 14;

async function readSnapshot(): Promise<DiagSnapshot> {
  let webview: DiagSnapshot['webview'];
  try {
    webview = { ...(await getPlatform().window.zoomSettings()) };
  } catch (e) {
    webview = { error: e instanceof Error ? e.message : String(e) };
  }
  return {
    canvasZoom: useStore.getState().camera.zoom,
    page: {
      dpr: window.devicePixelRatio,
      innerWidth: window.innerWidth,
      innerHeight: window.innerHeight,
      visualScale: window.visualViewport?.scale ?? null,
      userAgent: navigator.userAgent,
    },
    webview,
  };
}

/** Hidden panel (Ctrl+Shift+D, or Help > Gesture diagnostics) that shows live wheel/pointer/touch/gesture input. */
export function GestureDiagnostics() {
  const open = useGestureDiag((s) => s.open);
  return open ? <Panel /> : null;
}

function Panel() {
  const close = useGestureDiag((s) => s.close);
  const zoom = useStore((s) => s.camera.zoom);
  const log = useRef(createEventLog(300));
  const [, bump] = useState(0);
  const [snap, setSnap] = useState<DiagSnapshot | null>(null);
  const [copied, setCopied] = useState(false);
  const refresh = () => void readSnapshot().then(setSnap);
  const setPinch = async (on: boolean) => {
    await getPlatform().window.setZoomOptions({ pinchZoom: on });
    refresh();
  };

  useEffect(() => {
    const stop = attachRecorder(window, log.current, () => bump((n) => n + 1));
    refresh();
    return stop;
  }, []);

  const copy = async () => {
    const fresh = await readSnapshot();
    setSnap(fresh);
    await navigator.clipboard.writeText(buildReport(fresh, log.current));
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  const recent = log.current.events.slice(-SHOWN).reverse();
  const counts = [...log.current.counts.entries()].sort(([a], [b]) => a.localeCompare(b));
  return (
    <div
      className="fixed bottom-3 right-3 z-[60] w-[420px] rounded-xl border border-line bg-panel p-3 text-[11.5px] shadow-2xl shadow-black/40"
      role="dialog"
      aria-label="Gesture diagnostics"
    >
      <div className="flex items-center gap-2">
        <div className="flex-1 text-[12.5px] font-medium text-fg">Gesture diagnostics</div>
        <button
          className="rounded-lg bg-panel-3 px-2 py-1 text-fg hover:bg-panel-2"
          onClick={() => void copy()}
        >
          {copied ? 'Copied' : 'Salin laporan'}
        </button>
        <button
          className="rounded-lg px-2 py-1 text-fg-muted hover:bg-panel-3"
          onClick={() => log.current.clear()}
        >
          Clear
        </button>
        <button
          title="Close"
          aria-label="Close"
          onClick={close}
          className="flex h-7 w-7 items-center justify-center rounded-lg text-fg-subtle hover:bg-panel-3 hover:text-fg"
        >
          <X size={14} />
        </button>
      </div>
      <div className="mt-2 grid grid-cols-2 gap-x-3 gap-y-0.5 text-fg-muted">
        <span>Canvas zoom</span>
        <span className="text-fg">{Math.round(zoom * 10000) / 100}%</span>
        <span>Page zoom (visualViewport)</span>
        <span className="text-fg">{snap?.page.visualScale ?? 'n/a'}</span>
        {snap &&
          snap.webview &&
          !('error' in snap.webview) &&
          Object.entries(snap.webview).map(([k, v]) => (
            <span key={k} className="contents">
              <span>{k}</span>
              <span className="break-all text-fg">{fmtValue(v)}</span>
            </span>
          ))}
        {snap?.webview && 'error' in snap.webview && (
          <span className="col-span-2 text-fg">webview: {String(snap.webview.error)}</span>
        )}
      </div>
      {snap?.webview && !('error' in snap.webview) && (
        <div className="mt-2 flex items-center gap-2 text-fg-muted">
          <span>Pinch zoom (WebView2):</span>
          <button
            className="rounded-lg bg-panel-3 px-2 py-0.5 text-fg hover:bg-panel-2"
            onClick={() => void setPinch(true)}
          >
            On
          </button>
          <button
            className="rounded-lg bg-panel-3 px-2 py-0.5 text-fg hover:bg-panel-2"
            onClick={() => void setPinch(false)}
          >
            Off
          </button>
          <span>then pinch on the canvas</span>
        </div>
      )}
      <div className="mt-2 text-fg-muted">
        {counts.length
          ? counts.map(([t, n]) => `${t}:${n}`).join('  ')
          : 'Pinch, scroll or touch the canvas: events appear here.'}
      </div>
      <ul className="mt-1 max-h-56 overflow-y-auto font-mono text-[10.5px] leading-snug text-fg">
        {recent.map((e, i) => (
          <li key={`${e.at}-${i}`} className="truncate">
            <span className="text-fg-subtle">+{Math.round(e.at)}</span> {e.type} {e.detail}
          </li>
        ))}
      </ul>
    </div>
  );
}
