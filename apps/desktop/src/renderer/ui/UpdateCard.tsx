import { Download, RefreshCw, X } from 'lucide-react';
import { dismissUpdate, installBlockers, requestInstall, saveAllAndInstall, updateCardVisible, useUpdates, waitForAgents } from '../lib/updates';
import { useStore } from '../lib/store';
import { Button, cn } from './controls';

/* Bottom-right update toast (same stack as the export cards): downloading → ready to install. */

export function useUpdateCardVisible() {
  return useUpdates((ui) => updateCardVisible(ui));
}

export function UpdateCard() {
  const ui = useUpdates();
  const docs = useStore((s) => s.docs);
  const runs = useStore((s) => s.runs);
  const s = ui.state;
  if (!s || !updateCardVisible(ui)) return null;
  const ready = s.status === 'ready';
  const { unsaved } = installBlockers(docs, runs);
  return (
    <div className="rounded-xl border border-line bg-panel p-3 shadow-2xl shadow-black/30" role="status">
      <div className="flex items-start gap-2">
        {ready ? <RefreshCw size={15} className="mt-0.5 shrink-0 text-accent" /> : <Download size={15} className="mt-0.5 shrink-0 text-fg-muted" />}
        <div className="min-w-0 flex-1">
          <div className="text-[12.5px] font-medium text-fg">ArchaDev {s.version} {ready ? 'is ready' : 'available'}</div>
          <div className="mt-0.5 text-[11.5px] text-fg-muted">
            {ui.waiting ? 'Waiting for the agent to finish…' : ready ? 'Ready to install' : `Downloading ${s.percent ?? 0}%`}
          </div>
        </div>
        <button title="Hide" aria-label="Hide" onClick={dismissUpdate} className="-mr-1 -mt-1 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-fg-subtle hover:bg-panel-3 hover:text-fg"><X size={14} /></button>
      </div>
      {!ready && <div className="mt-2 h-1 overflow-hidden rounded-full bg-panel-3"><div className="h-full rounded-full bg-accent transition-[width]" style={{ width: `${s.percent ?? 0}%` }} /></div>}
      {ready && ui.ask === 'agent' && (
        <p className="mt-2 text-[11.5px] leading-relaxed text-fg-muted">An agent is still working. Restarting now would stop it.</p>
      )}
      {ready && ui.ask === 'unsaved' && (
        <p className="mt-2 text-[11.5px] leading-relaxed text-fg-muted">Unsaved changes in {unsaved.map((d) => `“${d.name}”`).join(', ') || 'a document'}. Save before restarting.</p>
      )}
      {ready && (
        <div className={cn('mt-2 flex gap-1.5')}>
          {ui.ask === 'agent' ? <Button variant="primary" onClick={waitForAgents}>Wait for the agent</Button>
            : ui.ask === 'unsaved' ? <Button variant="primary" onClick={() => void saveAllAndInstall()}>Save all &amp; restart</Button>
            : <Button variant="primary" disabled={ui.waiting} onClick={() => void requestInstall()}>Restart &amp; update</Button>}
          <Button variant="ghost" onClick={dismissUpdate}>Later</Button>
        </div>
      )}
    </div>
  );
}
