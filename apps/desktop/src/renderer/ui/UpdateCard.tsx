import { Download, RefreshCw, X } from 'lucide-react';
import { dismissUpdate, requestInstall, saveAllAndInstall, updateCardVisible, useUpdates, waitForAgents } from '../lib/updates';
import { Button } from './controls';

/* Bottom-right update toast (same stack as the export cards): downloading → ready to install. */

export function useUpdateCardVisible() {
  return useUpdates((ui) => updateCardVisible(ui));
}

export function UpdateCard() {
  const ui = useUpdates();
  const s = ui.state;
  if (!s || !updateCardVisible(ui)) return null;
  const ready = s.status === 'ready';
  const running = ui.blocked.some((w) => w.running > 0);
  const hung = ui.blocked.some((w) => w.unresponsive);
  const unsaved = ui.blocked.some((w) => w.unsaved.length > 0);
  return (
    <div className="rounded-xl border border-line bg-panel p-3 shadow-2xl shadow-black/30" role="status">
      <div className="flex items-start gap-2">
        {ready ? <RefreshCw size={15} className="mt-0.5 shrink-0 text-accent" /> : <Download size={15} className="mt-0.5 shrink-0 text-fg-muted" />}
        <div className="min-w-0 flex-1">
          <div className="text-[12.5px] font-medium text-fg">ArchaDev {s.version} {ready ? 'is ready' : 'available'}</div>
          <div className="mt-0.5 text-[11.5px] text-fg-muted">
            {ui.waiting ? 'Waiting for agents to finish…' : ready ? 'Ready to install' : `Downloading ${s.percent ?? 0}%`}
          </div>
        </div>
        <button title="Hide" aria-label="Hide" onClick={dismissUpdate} className="-mr-1 -mt-1 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-fg-subtle hover:bg-panel-3 hover:text-fg"><X size={14} /></button>
      </div>
      {!ready && <div className="mt-2 h-1 overflow-hidden rounded-full bg-panel-3"><div className="h-full rounded-full bg-accent transition-[width]" style={{ width: `${s.percent ?? 0}%` }} /></div>}
      {ready && ui.ask === 'blocked' && (
        <ul className="mt-2 space-y-1 text-[11.5px] leading-relaxed text-fg-muted">
          {ui.blocked.map((w) => (
            <li key={w.window}>
              <span className="text-fg">{w.window}</span>
              {w.unresponsive && <> · not responding, may hold unsaved work</>}
              {w.unsaved.length > 0 && <> · unsaved: {w.unsaved.join(', ')}</>}
              {w.running > 0 && <> · {w.running === 1 ? 'an agent is' : `${w.running} agents are`} still working</>}
            </li>
          ))}
        </ul>
      )}
      {ready && (
        <div className="mt-2 flex flex-wrap gap-1.5">
          {ui.ask === 'blocked' ? (
            <>
              {running && <Button variant="primary" onClick={waitForAgents}>Wait for agents</Button>}
              {unsaved && <Button variant={running ? 'secondary' : 'primary'} onClick={() => void saveAllAndInstall()}>Save all here &amp; restart</Button>}
              <Button variant="secondary" onClick={() => void requestInstall()}>Check again</Button>
              {hung && <Button variant="danger" onClick={() => void requestInstall(false, true)}>Restart anyway</Button>}
            </>
          ) : <Button variant="primary" disabled={ui.waiting} onClick={() => void requestInstall()}>Restart &amp; update</Button>}
          <Button variant="ghost" onClick={dismissUpdate}>Later</Button>
        </div>
      )}
    </div>
  );
}
