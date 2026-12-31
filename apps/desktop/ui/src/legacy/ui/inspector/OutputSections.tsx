import { useEffect, useRef, useState } from 'react';
import { Check as CheckIcon, ChevronDown, Component, Copy, Crosshair, Download, Plus, RefreshCw, Sparkles, Unlink } from 'lucide-react';
import { componentMeta, contextOf, detachOps, instanceOf, instancesOf, makeComponentOps, syncInstanceOps } from '@archa/core';
import type { Node } from '@archa/schema';
import { commit, EXPORT_KINDS, exportEach, exportNode, readingOrder, setExportExpanded, toast, useStore, type ExportKind } from '../../lib/store';
import { codeFor } from '../../lib/code-export';
import { revealNode } from '../../lib/thumbs';
import { cn, Section } from '../controls';
import { Dropdown } from '../Dropdown';
import { PdfExportPanel } from './PdfExportPanel';
import { WebsiteExportPanel } from './WebsiteExportPanel';
import { patchNodes } from './shared';

/* Design panel: component status, context for agents, code and export (blueprint APP_UI/04). */

const smallBtn = 'flex h-8 items-center justify-center gap-1.5 rounded-lg bg-panel-2 px-2.5 text-[12px] text-fg-muted hover:bg-panel-3 hover:text-fg disabled:pointer-events-none disabled:opacity-40';

function run(label: string, fn: () => Parameters<typeof commit>[1]) {
  try { void commit(label, fn()); } catch (e) { toast((e as Error).message, 'error'); }
}

/** "Create component" for a plain frame; status and actions for a main or an instance. */
export function ComponentRow({ node: n }: { node: Node }) {
  const doc = useStore((s) => s.doc)!;
  const main = instanceOf(n);
  if (main) {
    const m = doc.get(main);
    return (
      <div className="border-b border-line px-4 py-2.5">
        <div className="mb-2 truncate text-[11.5px] text-fg-muted">Instance of <span className="text-accent-fg">{m?.name ?? 'a deleted component'}</span></div>
        <div className="grid grid-cols-3 gap-1.5">
          <button disabled={!m} className={smallBtn} title="Drop this instance's own changes and take the main's look again" onClick={() => run('Reset instance', () => syncInstanceOps(doc, n.id, { reset: true }))}><RefreshCw size={12} />Reset</button>
          <button disabled={!m} className={smallBtn} onClick={() => m && revealNode(m.id)}><Crosshair size={12} />Main</button>
          <button className={smallBtn} onClick={() => run('Detach instance', () => detachOps(doc, n.id))}><Unlink size={12} />Detach</button>
        </div>
      </div>
    );
  }
  if (componentMeta(n)) {
    const count = instancesOf(doc, n.id).length;
    return (
      <div className="flex items-center gap-2 border-b border-line px-4 py-2.5">
        <Component size={14} className="shrink-0 text-accent-fg" />
        <span className="min-w-0 flex-1 truncate text-[11.5px] text-fg-muted">Component · {count} instance{count === 1 ? '' : 's'}</span>
        <button disabled={!count} className={smallBtn} title="Push this main's changes to every instance (their own edits stay)"
          onClick={() => run('Sync instances', () => instancesOf(doc, n.id).flatMap((i) => syncInstanceOps(doc, i.id)))}><RefreshCw size={12} />Sync</button>
      </div>
    );
  }
  if (n.type !== 'frame') return null;
  return (
    <div className="border-b border-line px-4 py-2.5">
      <button className={cn(smallBtn, 'w-full')} title="Reusable piece: agents see it in their component list and place instances instead of rebuilding it"
        onClick={() => run('Create component', () => makeComponentOps(doc, n.id))}><Component size={13} />Create component</button>
    </div>
  );
}

/** Free-text notes for agents on this layer; they show up in the agent's state and in outline / inspect. */
export function ContextSection({ node: n }: { node: Node }) {
  const note = contextOf(n);
  return (
    <Section title="Context" action={<span title="Agents read this note whenever they work on this layer" className="flex h-7 w-7 items-center justify-center text-fg-subtle"><Sparkles size={13} /></span>}>
      <textarea key={n.id + note} defaultValue={note} rows={2} spellCheck
        placeholder="Notes for agents: what this is for, content rules, what must not change…"
        onBlur={(e) => {
          const v = e.target.value.trim();
          if (v === note) return;
          const meta: Record<string, unknown> = { ...n.meta, context: v };
          if (!v) delete meta.context;
          void patchNodes([n.id], { meta }, v ? 'Edit context' : 'Clear context');
        }}
        onKeyDown={(e) => { e.stopPropagation(); if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) (e.target as HTMLTextAreaElement).blur(); }}
        className="min-h-[52px] w-full resize-y rounded-lg bg-panel-2 px-2 py-1.5 text-[12px] leading-relaxed ring-1 ring-transparent placeholder:text-fg-subtle focus:ring-accent" />
    </Section>
  );
}

type CodeStyle = 'tailwind' | 'css';
/** Kept across selections, like the last export settings in other design tools. */
let lastCode: CodeStyle = 'tailwind';
let lastScale = '2';

export function CodeSection({ nodeId }: { nodeId: string }) {
  const client = useStore((s) => s.client);
  const docId = useStore((s) => s.activeDocId);
  const doc = useStore((s) => s.doc);
  const [style, setStyle] = useState<CodeStyle>(lastCode);
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    if (!client || !docId || !doc) return;
    try {
      const code = await codeFor(doc, docId, nodeId, style); // TAURI-PORT: renderer-side, v1 exporters
      await navigator.clipboard.writeText(code);
      setCopied(true);
      setTimeout(() => setCopied(false), 1400);
    } catch (e) {
      toast(`Copy failed: ${(e as Error).message}`, 'error');
    }
  };
  return (
    <Section title="Code">
      <Dropdown variant="field" placement="auto" menuWidth="trigger" title="Code style" value={style} onChange={(v) => { lastCode = v; setStyle(v); }}
        options={[{ value: 'tailwind', label: 'HTML + Tailwind', hint: 'Utility classes' }, { value: 'css', label: 'HTML + CSS', hint: 'One stylesheet' }]} />
      <div className="mt-2 grid grid-cols-2 gap-2">
        <button className={smallBtn} onClick={() => void copy()}>{copied ? <CheckIcon size={13} /> : <Copy size={13} />}{copied ? 'Copied' : 'Copy code'}</button>
        <button className={smallBtn} onClick={() => void exportNode(nodeId, style === 'tailwind' ? 'tailwind' : 'html')}><Download size={13} />Export</button>
      </div>
    </Section>
  );
}

const IMAGE_KINDS = EXPORT_KINDS.filter((k) => k.value !== 'html' && k.value !== 'tailwind');
const FORMAT_HINTS: Partial<Record<ExportKind, string>> = { png: 'Lossless, transparency', jpg: 'Smallest, photos', svg: 'Vector, editable', pdf: 'Multi-page, print', website: 'Pages, CSS, assets' };

/** One layer: one file. PDF: its own panel (quality, pages, background export). Other formats with several layers write one file per layer. */
export function ExportSection({ ids, hasFrame = false, isDocumentExport = false }: { ids: string[]; hasFrame?: boolean; isDocumentExport?: boolean }) {
  const expanded = useStore((s) => s.exportExpanded);
  const lastExportedFormat = useStore((s) => s.lastExportedFormat);
  const exportKindOverride = useStore((s) => s.exportKindOverride);
  const exportRequestSeq = useStore((s) => s.exportRequestSeq);
  const defaultKind: ExportKind = exportKindOverride ?? lastExportedFormat ?? (isDocumentExport || hasFrame ? 'pdf' : 'png');
  const [pickedKind, setPickedKind] = useState<ExportKind | null>(null);
  const [scale, setScale] = useState(lastScale);
  const rootRef = useRef<HTMLDivElement>(null);

  const kind: ExportKind = exportKindOverride ?? pickedKind ?? defaultKind;

  useEffect(() => {
    if (exportRequestSeq > 0) setPickedKind(null);
  }, [exportRequestSeq]);

  useEffect(() => {
    if (exportRequestSeq > 0 && expanded) {
      rootRef.current?.scrollIntoView?.({ block: 'nearest', behavior: 'smooth' });
    }
  }, [exportRequestSeq, expanded]);

  const raster = kind === 'png' || kind === 'jpg';
  const doc = useStore((s) => s.doc);
  const pages = doc ? readingOrder(doc, ids).length : ids.length;
  const many = pages > 1;
  const run = () => {
    if (!ids.length) return;
    if (!many) return exportNode(ids[0]!, kind, Number(scale));
    if (kind !== 'html' && kind !== 'tailwind' && kind !== 'pdf' && kind !== 'website') return exportEach(ids, kind, Number(scale));
  };
  return (
    <div ref={rootRef} className="border-b border-line px-4 py-3">
      <button type="button" aria-expanded={expanded} onClick={() => setExportExpanded(!expanded)}
        className={cn('flex h-6 w-full items-center justify-between gap-1 text-left', expanded && 'mb-2')}>
        <span className="text-[12px] font-semibold text-fg">Export</span>
        <span className="-mr-1.5 flex h-7 w-7 items-center justify-center rounded-lg text-fg-muted hover:bg-panel-3 hover:text-fg">
          {expanded ? <ChevronDown size={14} /> : <Plus size={14} />}
        </span>
      </button>
      {expanded && (
        <>
          <div className="flex gap-2">
            {raster && (
              <div className="w-[72px] shrink-0">
                <Dropdown variant="field" placement="auto" menuWidth="trigger" title="Scale" value={scale}
                  onChange={(next) => { lastScale = next; setScale(next); }}
                  options={['1', '2', '3', '4'].map((v) => ({ value: v, label: `${v}x` }))} />
              </div>
            )}
            <Dropdown variant="field" placement="auto" menuWidth="trigger" className="flex-1" title="Format" value={kind}
              onChange={(next) => { setPickedKind(next); if (exportKindOverride) useStore.setState({ exportKindOverride: null }); }}
              options={IMAGE_KINDS.map(({ value, label }) => ({ value, label, hint: FORMAT_HINTS[value] }))} />
          </div>
          {kind === 'pdf' && <PdfExportPanel ids={ids} />}
          {kind === 'website' && <WebsiteExportPanel ids={ids} />}
          {kind !== 'pdf' && kind !== 'website' && !ids.length && <p className="mt-1.5 text-[11px] text-fg-subtle">Select layers on the canvas to export as {IMAGE_KINDS.find((k) => k.value === kind)?.label}.</p>}
          {kind !== 'pdf' && kind !== 'website' && many && <p className="mt-1.5 text-[11px] text-fg-subtle">{pages} files, one per layer, into a folder you pick.</p>}
          {kind !== 'pdf' && kind !== 'website' && (
            <button onClick={() => void run()} disabled={!ids.length} className={cn(smallBtn, 'mt-2 w-full')}>
              <Download size={13} />Export {IMAGE_KINDS.find((k) => k.value === kind)?.label}
            </button>
          )}
        </>
      )}
    </div>
  );
}
