import { useState, type ReactNode } from 'react';
import { ChevronDown, ChevronUp, ExternalLink, FileText, Film, FolderOpen, Globe, RotateCcw, X, type LucideIcon } from 'lucide-react';
import { formatBytes, type WebsiteResult } from '@archa/protocol';
import { getPlatform } from '@archa/platform'; // TAURI-PORT:
import type { Job, JobState } from '../lib/job-queue';
import { pdfJobs, type PdfDone } from '../lib/pdf-export';
import { websiteJobs } from '../lib/website-export';
import { videoJobs, type VideoDone } from '../lib/video-export';
import { useStore } from '../lib/store';
import { cn } from './controls';
import { RIGHT_WIDTH } from './RightPanel';
import { UpdateCard, useUpdateCardVisible } from './UpdateCard';

/*
 * Background PDF and website exports, bottom-right (blueprint RENDERING/05, 06): one card per job
 * with its progress and Cancel; done cards show summary + Open / Show in folder and leave by
 * themselves; failed cards stay with Retry. More than three collapse into a summary that expands.
 */

const PDF_PHASE: Record<string, string> = { load: 'Laying out pages', images: 'Preparing images', page: 'Page', finish: 'Optimizing file' };
const WEBSITE_PHASE: Record<string, string> = { images: 'Optimizing images', fonts: 'Fonts', pages: 'Writing files', zip: 'Zipping', finish: 'Finishing' };

type StackItem =
  | { kind: 'pdf'; job: Job<PdfDone> }
  | { kind: 'website'; job: Job<WebsiteResult> }
  | { kind: 'video'; job: Job<VideoDone> };

export function PdfJobsStack() {
  const pdf = useStore((s) => s.pdfJobs);
  const website = useStore((s) => s.websiteJobs);
  const video = useStore((s) => s.videoJobs);
  const rightOpen = useStore((s) => s.rightOpen);
  const [expanded, setExpanded] = useState(false);
  const items: StackItem[] = [
    ...pdf.map((job): StackItem => ({ kind: 'pdf', job })),
    ...website.map((job): StackItem => ({ kind: 'website', job })),
    ...video.map((job): StackItem => ({ kind: 'video', job })),
  ];
  const updateVisible = useUpdateCardVisible();
  if (!items.length && !updateVisible) return null;
  const collapsed = items.length > 3 && !expanded;
  const running = items.filter((i) => i.job.state === 'running').length;
  const queued = items.filter((i) => i.job.state === 'queued').length;
  const shown = collapsed ? items.filter((i) => i.job.state === 'running').slice(0, 2) : items;
  const onlyPdf = website.length === 0 && video.length === 0;
  return (
    // Bottom-right of the canvas: left of the Design panel, so its Export button stays reachable.
    <div className="no-drag fixed bottom-4 z-50 flex w-[320px] flex-col gap-2 transition-[right]" style={{ right: rightOpen ? RIGHT_WIDTH + 24 : 16 }} aria-live="polite">
      <UpdateCard />
      {items.length > 3 && (
        <button onClick={() => setExpanded(!expanded)} className="flex h-9 items-center gap-2 rounded-xl border border-line bg-panel px-3 text-left text-[12px] text-fg shadow-2xl shadow-black/30 hover:bg-panel-2">
          <FileText size={14} className="text-fg-muted" />
          <span className="flex-1">{items.length} {onlyPdf ? 'PDF ' : ''}exports{running ? ` · ${running} running` : ''}{queued ? ` · ${queued} queued` : ''}</span>
          {expanded ? <ChevronDown size={14} /> : <ChevronUp size={14} />}
        </button>
      )}
      {shown.map((item) => item.kind === 'pdf'
        ? <PdfJobCard key={`pdf:${item.job.id}`} job={item.job} />
        : item.kind === 'video'
          ? <VideoJobCard key={`video:${item.job.id}`} job={item.job} />
          : <WebsiteJobCard key={`web:${item.job.id}`} job={item.job} />)}
    </div>
  );
}

function PdfJobCard({ job: j }: { job: Job<PdfDone> }) {
  const p = j.progress;
  const share = j.state === 'done' ? 1 : !p ? 0 : p.phase === 'load' ? 0.05 : p.phase === 'images' ? 0.05 + 0.4 * (p.total ? p.done / p.total : 0) : p.phase === 'page' ? 0.45 + 0.45 * (p.total ? p.done / p.total : 0) : 0.95;
  const status = j.state === 'queued' ? 'Queued'
    : j.state === 'running' ? (!p ? 'Starting…' : p.phase === 'page' ? `Page ${Math.min(p.done + 1, p.total)} of ${p.total}` : p.phase === 'images' ? `${PDF_PHASE.images} ${p.done} of ${p.total}` : `${PDF_PHASE[p.phase] ?? p.phase}…`)
    : j.state === 'done' && j.result ? `${formatBytes(j.result.bytes)} · ${(j.result.ms / 1000).toFixed(1)} s${j.result.files.length > 1 ? ` · ${j.result.files.length} files` : ''}`
    : j.state === 'failed' ? j.error ?? 'Failed' : 'Cancelled';
  const file = j.result?.files[0];
  return (
    <JobCardShell
      icon={FileText}
      label={j.label}
      state={j.state}
      status={status}
      share={share}
      onCancel={() => pdfJobs.cancel(j.id)}
      onDismiss={() => pdfJobs.dismiss(j.id)}
      onRetry={() => pdfJobs.retry(j.id)}
      doneActions={file ? (
        <>
          <Action onClick={() => void getPlatform().archa.openFile(file)}><ExternalLink size={13} />Open</Action> // TAURI-PORT:
          <Action onClick={() => void getPlatform().archa.showInFolder(file)}><FolderOpen size={13} />Show in folder</Action> // TAURI-PORT:
        </>
      ) : null}
    />
  );
}

function WebsiteJobCard({ job: j }: { job: Job<WebsiteResult> }) {
  const p = j.progress;
  const ratio = p && p.total ? p.done / p.total : 0;
  const share = j.state === 'done' ? 1 : !p ? 0
    : p.phase === 'images' ? 0.05 + 0.4 * ratio
    : p.phase === 'fonts' ? 0.45 + 0.1 * ratio
    : p.phase === 'pages' ? 0.55 + 0.35 * ratio
    : p.phase === 'zip' ? 0.9 + 0.05 * ratio
    : 0.95;
  const phaseLabel = p ? (WEBSITE_PHASE[p.phase] ?? p.phase) : '';
  const status = j.state === 'queued' ? 'Queued'
    : j.state === 'running' ? (!p ? 'Starting…' : (p.phase === 'images' || p.phase === 'pages') && p.total > 0 ? `${phaseLabel} ${p.done} of ${p.total}` : `${phaseLabel}…`)
    : j.state === 'done' && j.result ? `${j.result.files} files · ${formatBytes(j.result.bytes)}`
    : j.state === 'failed' ? j.error ?? 'Failed' : 'Cancelled';
  const index = j.result?.index;
  return (
    <JobCardShell
      icon={Globe}
      label={j.label}
      state={j.state}
      status={status}
      share={share}
      onCancel={() => websiteJobs.cancel(j.id)}
      onDismiss={() => websiteJobs.dismiss(j.id)}
      onRetry={() => websiteJobs.retry(j.id)}
      doneActions={index ? (
        <>
          <Action onClick={() => void getPlatform().archa.openHtml(index)}><ExternalLink size={13} />Open</Action> // TAURI-PORT:
          <Action onClick={() => void getPlatform().archa.showInFolder(index)}><FolderOpen size={13} />Show folder</Action> // TAURI-PORT:
        </>
      ) : null}
    />
  );
}

const VIDEO_PHASE: Record<string, string> = { frames: 'Rendering frame', encode: 'Encoding' };

function VideoJobCard({ job: j }: { job: Job<VideoDone> }) {
  const p = j.progress;
  const ratio = p && p.total ? p.done / p.total : 0;
  const share = j.state === 'done' ? 1 : !p ? 0 : p.phase === 'encode' ? 0.97 : 0.95 * ratio;
  const status = j.state === 'queued' ? 'Queued'
    : j.state === 'running' ? (!p ? 'Starting�' : p.phase === 'frames' ? `${VIDEO_PHASE.frames} ${Math.min(p.done + 1, p.total)} of ${p.total}` : `${VIDEO_PHASE[p.phase] ?? p.phase}�`)
    : j.state === 'done' && j.result ? `${formatBytes(j.result.bytes)} � ${(j.result.ms / 1000).toFixed(1)} s`
    : j.state === 'failed' ? j.error ?? 'Failed' : 'Cancelled';
  const file = j.result?.path;
  return (
    <JobCardShell
      icon={Film}
      label={j.label}
      state={j.state}
      status={status}
      share={share}
      onCancel={() => videoJobs.cancel(j.id)}
      onDismiss={() => videoJobs.dismiss(j.id)}
      onRetry={() => videoJobs.retry(j.id)}
      doneActions={file ? (
        <>
          <Action onClick={() => void getPlatform().archa.openFile(file)}><ExternalLink size={13} />Play</Action> {/* TAURI-PORT: */}
          <Action onClick={() => void getPlatform().archa.showInFolder(file)}><FolderOpen size={13} />Show in folder</Action> {/* TAURI-PORT: */}
        </>
      ) : null}
    />
  );
}

function JobCardShell({ icon: Icon, label, state, status, share, onCancel, onDismiss, onRetry, doneActions }: {
  icon: LucideIcon;
  label: string;
  state: JobState;
  status: string;
  share: number;
  onCancel: () => void;
  onDismiss: () => void;
  onRetry: () => void;
  doneActions?: ReactNode;
}) {
  return (
    <div className="rounded-xl border border-line bg-panel p-3 shadow-2xl shadow-black/30">
      <div className="flex items-start gap-2">
        <Icon size={15} className={cn('mt-0.5 shrink-0', state === 'failed' ? 'text-danger' : state === 'done' ? 'text-accent' : 'text-fg-muted')} />
        <div className="min-w-0 flex-1">
          <div className="truncate text-[12.5px] font-medium text-fg" title={label}>{label}</div>
          <div className={cn('mt-0.5 text-[11.5px]', state === 'failed' ? 'text-danger' : 'text-fg-muted')}>{status}</div>
        </div>
        {(state === 'queued' || state === 'running')
          ? <CardButton title="Cancel export" onClick={onCancel}><X size={14} /></CardButton>
          : <CardButton title="Dismiss" onClick={onDismiss}><X size={14} /></CardButton>}
      </div>
      {(state === 'running' || state === 'queued') && (
        <div className="mt-2 h-1 overflow-hidden rounded-full bg-panel-3"><div className="h-full rounded-full bg-accent transition-[width]" style={{ width: `${share * 100}%` }} /></div>
      )}
      {state === 'done' && doneActions && (
        <div className="mt-2 flex gap-1.5">{doneActions}</div>
      )}
      {(state === 'failed' || state === 'cancelled') && (
        <div className="mt-2 flex gap-1.5"><Action onClick={onRetry}><RotateCcw size={13} />Retry</Action></div>
      )}
    </div>
  );
}

function CardButton({ title, onClick, children }: { title: string; onClick: () => void; children: ReactNode }) {
  return <button title={title} aria-label={title} onClick={onClick} className="-mr-1 -mt-1 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-fg-subtle hover:bg-panel-3 hover:text-fg">{children}</button>;
}

function Action({ onClick, children }: { onClick: () => void; children: ReactNode }) {
  return <button onClick={onClick} className="flex h-7 items-center gap-1.5 rounded-lg bg-panel-2 px-2.5 text-[11.5px] text-fg hover:bg-panel-3">{children}</button>;
}
