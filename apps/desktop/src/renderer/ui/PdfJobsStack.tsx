import { useState } from 'react';
import { ChevronDown, ChevronUp, ExternalLink, FileText, FolderOpen, RotateCcw, X } from 'lucide-react';
import { formatBytes } from '@archa/protocol';
import type { Job } from '../lib/job-queue';
import { pdfJobs, type PdfDone } from '../lib/pdf-export';
import { useStore } from '../lib/store';
import { cn } from './controls';
import { RIGHT_WIDTH } from './RightPanel';

/*
 * Background PDF exports, bottom-right (blueprint RENDERING/05): one card per job with its progress and
 * Cancel; done cards show size + time with Open / Show in folder and leave by themselves; failed cards
 * stay with Retry. More than three collapse into a summary that expands.
 */

const PHASE: Record<string, string> = { load: 'Laying out pages', images: 'Preparing images', page: 'Page', finish: 'Optimizing file' };

export function PdfJobsStack() {
  const jobs = useStore((s) => s.pdfJobs);
  const rightOpen = useStore((s) => s.rightOpen);
  const [expanded, setExpanded] = useState(false);
  if (!jobs.length) return null;
  const collapsed = jobs.length > 3 && !expanded;
  const running = jobs.filter((j) => j.state === 'running').length, queued = jobs.filter((j) => j.state === 'queued').length;
  const shown = collapsed ? jobs.filter((j) => j.state === 'running').slice(0, 2) : jobs;
  return (
    // Bottom-right of the canvas: left of the Design panel, so its Export button stays reachable.
    <div className="no-drag fixed bottom-4 z-50 flex w-[320px] flex-col gap-2 transition-[right]" style={{ right: rightOpen ? RIGHT_WIDTH + 24 : 16 }} aria-live="polite">
      {jobs.length > 3 && (
        <button onClick={() => setExpanded(!expanded)} className="flex h-9 items-center gap-2 rounded-xl border border-line bg-panel px-3 text-left text-[12px] text-fg shadow-2xl shadow-black/30 hover:bg-panel-2">
          <FileText size={14} className="text-fg-muted" />
          <span className="flex-1">{jobs.length} PDF exports{running ? ` · ${running} running` : ''}{queued ? ` · ${queued} queued` : ''}</span>
          {expanded ? <ChevronDown size={14} /> : <ChevronUp size={14} />}
        </button>
      )}
      {shown.map((j) => <JobCard key={j.id} job={j} />)}
    </div>
  );
}

function JobCard({ job: j }: { job: Job<PdfDone> }) {
  const p = j.progress;
  const share = j.state === 'done' ? 1 : !p ? 0 : p.phase === 'load' ? 0.05 : p.phase === 'images' ? 0.05 + 0.4 * (p.total ? p.done / p.total : 0) : p.phase === 'page' ? 0.45 + 0.45 * (p.total ? p.done / p.total : 0) : 0.95;
  const status = j.state === 'queued' ? 'Queued'
    : j.state === 'running' ? (!p ? 'Starting…' : p.phase === 'page' ? `Page ${Math.min(p.done + 1, p.total)} of ${p.total}` : p.phase === 'images' ? `${PHASE.images} ${p.done} of ${p.total}` : `${PHASE[p.phase] ?? p.phase}…`)
    : j.state === 'done' && j.result ? `${formatBytes(j.result.bytes)} · ${(j.result.ms / 1000).toFixed(1)} s${j.result.files.length > 1 ? ` · ${j.result.files.length} files` : ''}`
    : j.state === 'failed' ? j.error ?? 'Failed' : 'Cancelled';
  const file = j.result?.files[0];
  return (
    <div className="rounded-xl border border-line bg-panel p-3 shadow-2xl shadow-black/30">
      <div className="flex items-start gap-2">
        <FileText size={15} className={cn('mt-0.5 shrink-0', j.state === 'failed' ? 'text-danger' : j.state === 'done' ? 'text-accent' : 'text-fg-muted')} />
        <div className="min-w-0 flex-1">
          <div className="truncate text-[12.5px] font-medium text-fg" title={j.label}>{j.label}</div>
          <div className={cn('mt-0.5 text-[11.5px]', j.state === 'failed' ? 'text-danger' : 'text-fg-muted')}>{status}</div>
        </div>
        {(j.state === 'queued' || j.state === 'running')
          ? <CardButton title="Cancel export" onClick={() => pdfJobs.cancel(j.id)}><X size={14} /></CardButton>
          : <CardButton title="Dismiss" onClick={() => pdfJobs.dismiss(j.id)}><X size={14} /></CardButton>}
      </div>
      {(j.state === 'running' || j.state === 'queued') && (
        <div className="mt-2 h-1 overflow-hidden rounded-full bg-panel-3"><div className="h-full rounded-full bg-accent transition-[width]" style={{ width: `${share * 100}%` }} /></div>
      )}
      {j.state === 'done' && file && (
        <div className="mt-2 flex gap-1.5">
          <Action onClick={() => void window.archa.openFile(file)}><ExternalLink size={13} />Open</Action>
          <Action onClick={() => void window.archa.showInFolder(file)}><FolderOpen size={13} />Show in folder</Action>
        </div>
      )}
      {(j.state === 'failed' || j.state === 'cancelled') && (
        <div className="mt-2 flex gap-1.5"><Action onClick={() => pdfJobs.retry(j.id)}><RotateCcw size={13} />Retry</Action></div>
      )}
    </div>
  );
}

function CardButton({ title, onClick, children }: { title: string; onClick: () => void; children: React.ReactNode }) {
  return <button title={title} aria-label={title} onClick={onClick} className="-mr-1 -mt-1 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-fg-subtle hover:bg-panel-3 hover:text-fg">{children}</button>;
}

function Action({ onClick, children }: { onClick: () => void; children: React.ReactNode }) {
  return <button onClick={onClick} className="flex h-7 items-center gap-1.5 rounded-lg bg-panel-2 px-2.5 text-[11.5px] text-fg hover:bg-panel-3">{children}</button>;
}
