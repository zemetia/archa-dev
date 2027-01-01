import { useEffect, useState } from 'react';
import { Clapperboard, Copy, FileText, FolderOpen, Globe, Minus, Plus, Save, Settings, Square, X } from 'lucide-react';
import { getPlatform } from '@archa/platform'; // TAURI-PORT: frameless window controls via platform adapter
import { AppMenu } from './AppMenu';
import { ProjectMenu } from './ProjectMenu';
import { activate, closeDoc, newDoc, openFile, save, useStore } from '../lib/store';
import { cn, IconButton } from './controls';
import { toggleBrowser } from './BrowserPanel';
import { openVideoStudio } from '../../features/video-studio';

export function TitleBar() {
  const docs = useStore((s) => s.docs);
  const active = useStore((s) => s.activeDocId);
  const agents = useStore((s) => s.agents);
  const running = useStore((s) => Object.keys(s.runs).length);
  const live = agents.length > 0 || running > 0;
  const browserOpen = useStore((s) => s.browserOpen);
  // TAURI-PORT: track maximized state for custom dark title bar restore/maximize glyph.
  const [maximized, setMaximized] = useState(false);
  const win = getPlatform().window;

  useEffect(() => {
    let disposed = false;
    const sync = () => {
      void win.isMaximized().then((m) => {
        if (!disposed) setMaximized(m);
      }).catch(() => {});
    };
    sync();
    const unsub = win.onResized(sync);
    return () => {
      disposed = true;
      unsub();
    };
  }, [win]);

  return (
    // TAURI-PORT: unified custom frameless dark title bar with drag region and far-right window controls.
    <div data-tauri-drag-region className="drag flex h-10 shrink-0 items-center gap-2 pl-3 pr-0">
      <div className="pr-1"><AppMenu /></div>
      <ProjectMenu />
      <div className="no-drag flex min-w-0 items-center gap-1 overflow-x-auto rounded-xl bg-panel p-1">
        {docs.map((d) => (
          <div key={d.id} onClick={() => void activate(d.id)}
            className={cn('group flex h-7 max-w-[220px] cursor-default items-center gap-1.5 rounded-lg pl-2.5 pr-1 text-[12px] text-fg-muted hover:bg-panel-2', d.id === active && 'bg-panel-3 text-fg hover:bg-panel-3')}>
            <FileText size={13} className="shrink-0" />
            <span className="truncate">{d.name}{d.filePath ? '.archa' : ''}</span>
            {d.dirty && <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-fg-muted" title="Unsaved changes" />}
            <button onClick={(e) => { e.stopPropagation(); void closeDoc(d.id); }}
              className="flex h-5 w-5 shrink-0 items-center justify-center rounded opacity-0 hover:bg-panel-3 group-hover:opacity-100" title="Close">
              <X size={12} />
            </button>
          </div>
        ))}
        <button onClick={() => void newDoc()} title="New file (Ctrl+N)" className="flex h-7 w-7 items-center justify-center rounded-lg text-fg-muted hover:bg-panel-2 hover:text-fg"><Plus size={14} /></button>
      </div>
      <div data-tauri-drag-region className="h-full flex-1" />
      <div className={cn('no-drag flex h-7 items-center gap-1.5 rounded-full px-3 text-[12px]', live ? 'bg-agent/15 text-agent' : 'bg-panel text-fg-subtle')}
        title={agents.map((a) => a.name).join(', ') || 'No agent connected'}>
        <span className={cn('h-1.5 w-1.5 rounded-full', live ? 'animate-pulse bg-agent' : 'bg-fg-subtle')} />
        {running ? (running > 1 ? `${running} sessions working` : 'Agent working') : agents.length ? `${agents.length} agent${agents.length > 1 ? 's' : ''} connected` : 'No agent'}
      </div>
      <IconButton title="Video AI (beta)" onClick={openVideoStudio}><Clapperboard size={16} /></IconButton>
      <IconButton title="Browser (Ctrl+Shift+B)" active={browserOpen} onClick={toggleBrowser}><Globe size={16} /></IconButton>
      <IconButton title="Open (Ctrl+O)" onClick={() => void openFile()}><FolderOpen size={16} /></IconButton>
      <IconButton title="Save (Ctrl+S)" onClick={() => void save()}><Save size={16} /></IconButton>
      <IconButton title="Settings (Ctrl+,)" onClick={() => useStore.setState({ settingsOpen: true })}><Settings size={16} /></IconButton>
      <div className="no-drag ml-1 flex h-full shrink-0 items-stretch">
        <button
          type="button"
          aria-label="Minimize"
          title="Minimize"
          onClick={() => void win.minimize()}
          className="flex h-full w-11 items-center justify-center text-fg-muted transition-colors hover:bg-panel-3 hover:text-fg"
        >
          <Minus size={14} strokeWidth={1.75} />
        </button>
        <button
          type="button"
          aria-label={maximized ? 'Restore' : 'Maximize'}
          title={maximized ? 'Restore' : 'Maximize'}
          onClick={() => void win.toggleMaximize()}
          className="flex h-full w-11 items-center justify-center text-fg-muted transition-colors hover:bg-panel-3 hover:text-fg"
        >
          {maximized ? <Copy size={12} strokeWidth={1.75} /> : <Square size={12} strokeWidth={1.75} />}
        </button>
        <button
          type="button"
          aria-label="Close"
          title="Close"
          onClick={() => void win.close()}
          className="flex h-full w-11 items-center justify-center text-fg-muted transition-colors hover:bg-danger hover:text-white"
        >
          <X size={15} strokeWidth={1.75} />
        </button>
      </div>
    </div>
  );
}
