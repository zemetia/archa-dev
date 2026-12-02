import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from 'react';
import { ChevronDown, Download } from 'lucide-react';
import { estimatePdfBytes, formatBytes, PDF_PRESETS, PRESET_INFO, presetOf, sizeWarning, withPreset, type EstimateInput, type PdfPreset, type PdfSettings } from '@archa/protocol';
import { allPages, loadPdfSettings, pagesFor, savePdfSettings, startPdfExport } from '../../lib/pdf-export';
import { useStore } from '../../lib/store';
import { cn, NumberField, Segmented, Switch, TextInput } from '../controls';
import { Dropdown } from '../Dropdown';

/*
 * PDF settings inline in Design → Export (blueprint RENDERING/05). A four-stop quality slider (Draft →
 * Print, Standard by default), one line describing the stop, a live size estimate, pages, output and
 * Advanced. Changing Advanced puts the slider in Custom until a stop is picked again. Export snapshots
 * the document and runs in the background (PdfJobsStack shows it). Settings are remembered per document.
 */

const smallBtn = 'flex h-8 items-center justify-center gap-1.5 rounded-lg bg-panel-2 text-[12px] text-fg hover:bg-panel-3';

export function PdfExportPanel({ ids: selection }: { ids: string[] }) {
  const doc = useStore((s) => s.doc);
  const client = useStore((s) => s.client);
  const docId = useStore((s) => s.activeDocId);
  const docKey = doc?.meta.id;
  const [s, setS] = useState<PdfSettings | null>(null);
  const [advanced, setAdvanced] = useState(false);
  const [input, setInput] = useState<EstimateInput | null>(null);
  const [starting, setStarting] = useState(false);

  // Reload only when the document changes, not on every edit.
  useEffect(() => { if (doc) setS(loadPdfSettings(doc)); }, [docKey]);
  const ids = useMemo(() => (doc && s ? pagesFor(doc, s, selection) : []), [doc, s, selection]);
  const idKey = Array.isArray(ids) ? ids.join(',') : '';
  useEffect(() => {
    if (!client || !docId || !idKey) { setInput(null); return; }
    let live = true;
    const t = setTimeout(() => client.call('export.pdfEstimate', { docId, nodeIds: idKey.split(',') }).then((r) => { if (live) setInput(r); }, () => { if (live) setInput(null); }), 150);
    return () => { live = false; clearTimeout(t); };
  }, [client, docId, idKey]);

  if (!doc || !s) return null;
  const change = (patch: Partial<PdfSettings>) => { const next = { ...s, ...patch }; setS(next); savePdfSettings(doc, next); };
  const preset = presetOf(s);
  const bytes = input ? estimatePdfBytes(input, s) : null;
  const warning = bytes !== null ? sizeWarning(bytes, s) : null;
  const pages = Array.isArray(ids) ? ids.length : 0;
  const describe = preset === 'custom'
    ? `Custom: ${s.imageDpi} dpi · ${s.imageFormat === 'lossless' ? 'lossless' : `Q${s.jpegQuality}`}${s.color === 'gray' ? ' · grayscale' : ''}`
    : `${PRESET_INFO[preset].label}: ${PRESET_INFO[preset].hint.toLowerCase()} · ${s.imageDpi} dpi · Q${s.jpegQuality}`;

  const go = async () => {
    if (!Array.isArray(ids) || starting) return;
    setStarting(true);
    try { await startPdfExport(ids, s); } finally { setStarting(false); }
  };

  return (
    <div className="mt-2">
      <QualitySlider value={preset} onPick={(p) => change(withPreset(s, p))} dpi={s.imageDpi} />
      <p className="mt-2 text-[11.5px] leading-snug text-fg-muted">{describe}</p>
      <div className="mt-1.5 flex items-baseline justify-between text-[12px]">
        <span className="text-fg-subtle">{pages} {pages === 1 ? 'page' : 'pages'}</span>
        <span className="font-semibold tabular-nums text-fg" title="Quick estimate from image sizes; the file usually lands within 25 %">{bytes === null ? '…' : `≈ ${formatBytes(bytes)}`}</span>
      </div>
      {warning && <p className="mt-2 rounded-lg bg-warn/15 px-2.5 py-2 text-[11.5px] leading-relaxed text-fg">{warning}</p>}

      <div className="mt-3 space-y-2">
        <Segmented value={s.pages} onChange={(v) => change({ pages: v })} options={[
          { value: 'selection', label: `Selected${selection.length ? ` · ${selection.length}` : ''}`, title: 'The selected frames, a page each' },
          { value: 'all', label: `All · ${allPages(doc).length}`, title: 'Every frame on the canvas, in reading order' },
          { value: 'range', label: 'Range', title: 'Pages by number, e.g. 1-3, 5' },
        ]} />
        {s.pages === 'range' && <TextInput value={s.range} onChange={(v) => change({ range: v })} placeholder="Pages, e.g. 1-3, 5" ariaLabel="Page range" />}
        {typeof ids === 'string' && <p className="text-[11.5px] text-danger">{ids}</p>}
        <Segmented value={s.output} onChange={(v) => change({ output: v })} options={[
          { value: 'single', label: 'One PDF', title: 'All pages in one file' },
          { value: 'per-page', label: 'PDF per page', title: 'One file per page, named after the file you pick' },
        ]} />
      </div>

      <button onClick={() => setAdvanced(!advanced)} aria-expanded={advanced} className="mt-2 flex h-7 items-center gap-1 text-[12px] text-fg-muted hover:text-fg">
        <ChevronDown size={13} className={cn('transition-transform', !advanced && '-rotate-90')} />Advanced
      </button>
      {advanced && (
        <div className="mt-1 space-y-2 rounded-lg border border-line p-2.5">
          <Row label="Images"><NumberField label="Max" value={s.imageDpi} min={36} max={1200} suffix="dpi" onCommit={(v) => change({ imageDpi: Math.round(v) })} /></Row>
          <Row label="Downsample"><NumberField label="Above" value={s.downsampleAbove} min={0} max={200} suffix="%" onCommit={(v) => change({ downsampleAbove: Math.round(v) })} /></Row>
          <Row label="Format">
            <Dropdown variant="field" placement="auto" menuWidth={200} title="Image format" value={s.imageFormat} onChange={(v) => change({ imageFormat: v })} options={[
              { value: 'auto', label: 'Automatic', description: 'Photos JPEG, graphics PNG' },
              { value: 'jpeg', label: 'JPEG', description: 'Smallest; transparency kept as a mask' },
              { value: 'lossless', label: 'Lossless PNG', description: 'Exact pixels, large files' },
            ]} />
          </Row>
          <Row label="JPEG">
            <div className="flex items-center gap-2">
              <input type="range" min={1} max={100} value={s.jpegQuality} aria-label="JPEG quality" disabled={s.imageFormat === 'lossless'}
                onChange={(e) => change({ jpegQuality: Number(e.target.value) })} className="min-w-0 flex-1 accent-accent disabled:opacity-40" />
              <span className="w-7 text-right text-[12px] tabular-nums text-fg">{s.jpegQuality}</span>
            </div>
          </Row>
          <Row label="Blur, effects"><NumberField label="Max" value={s.effectDpi} min={36} max={600} suffix="dpi" onCommit={(v) => change({ effectDpi: Math.round(v) })} /></Row>
          <Row label="Fonts"><span className="text-[11.5px] leading-snug text-fg-muted">Subset: only the letters used; text stays selectable</span></Row>
          <Row label="Colour">
            <Segmented value={s.color} onChange={(v) => change({ color: v })} options={[{ value: 'rgb', label: 'RGB', title: 'Full colour' }, { value: 'gray', label: 'Gray', title: 'Grayscale' }]} />
          </Row>
          <Row label="Metadata"><Toggle checked={s.stripMetadata} onChange={(v) => change({ stripMetadata: v })} text="Remove" /></Row>
          <Row label="Links"><Toggle checked={s.links} onChange={(v) => change({ links: v })} text="Keep clickable" /></Row>
        </div>
      )}

      <button onClick={() => void go()} disabled={!pages || starting} className={cn(smallBtn, 'mt-2 w-full disabled:pointer-events-none disabled:opacity-40')}>
        <Download size={13} />Export PDF{pages > 1 ? ` · ${pages} pages` : ''}
      </button>
    </div>
  );
}

/** Four stops, Draft → Print. Custom (Advanced changed) leaves the thumb muted where its resolution falls. */
function QualitySlider({ value, onPick, dpi }: { value: PdfPreset | 'custom'; onPick: (p: PdfPreset) => void; dpi: number }) {
  const track = useRef<HTMLDivElement>(null);
  const dragging = useRef(false);
  const index = value === 'custom' ? null : PDF_PRESETS.indexOf(value);
  const stopDpi = PDF_PRESETS.map((p) => PRESET_INFO[p].quality.imageDpi);
  // Custom: place the thumb between the stops its resolution sits between.
  const pos = index ?? (() => {
    if (dpi <= stopDpi[0]!) return 0;
    for (let i = 1; i < stopDpi.length; i++) if (dpi <= stopDpi[i]!) return i - 1 + (dpi - stopDpi[i - 1]!) / (stopDpi[i]! - stopDpi[i - 1]!);
    return stopDpi.length - 1;
  })();
  const pickAt = (clientX: number) => {
    const r = track.current?.getBoundingClientRect();
    if (!r) return;
    const i = Math.round(Math.min(1, Math.max(0, (clientX - r.left) / r.width)) * (PDF_PRESETS.length - 1));
    if (i !== index) onPick(PDF_PRESETS[i]!);
  };
  const onKey = (e: KeyboardEvent) => {
    const last = PDF_PRESETS.length - 1;
    const step = e.key === 'ArrowRight' || e.key === 'ArrowUp' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowDown' ? -1 : 0;
    // From Custom, the first arrow lands on the nearest stop in that direction.
    const i = e.key === 'Home' ? 0 : e.key === 'End' ? last : !step ? null : index !== null ? index + step : step > 0 ? Math.ceil(pos) : Math.floor(pos);
    if (i === null) return;
    e.preventDefault();
    e.stopPropagation();
    onPick(PDF_PRESETS[Math.min(last, Math.max(0, i))]!);
  };
  const pct = (pos / (PDF_PRESETS.length - 1)) * 100;
  return (
    <div>
      <div role="slider" tabIndex={0} aria-label="PDF quality" aria-valuemin={0} aria-valuemax={PDF_PRESETS.length - 1} aria-valuenow={index ?? undefined}
        aria-valuetext={value === 'custom' ? 'Custom' : PRESET_INFO[value].label} onKeyDown={onKey}
        onPointerDown={(e: PointerEvent) => { dragging.current = true; (e.target as HTMLElement).setPointerCapture?.(e.pointerId); pickAt(e.clientX); }}
        onPointerMove={(e: PointerEvent) => { if (dragging.current) pickAt(e.clientX); }}
        onPointerUp={() => { dragging.current = false; }}
        className="relative mx-2 h-6 cursor-pointer rounded-md outline-none focus-visible:ring-2 focus-visible:ring-accent">
        <div ref={track} className="absolute inset-x-0 top-1/2 h-1 -translate-y-1/2 rounded-full bg-panel-3">
          <div className={cn('h-full rounded-full', index === null ? 'bg-fg-subtle/40' : 'bg-accent')} style={{ width: `${pct}%` }} />
        </div>
        {PDF_PRESETS.map((p, i) => (
          <span key={p} className={cn('absolute top-1/2 h-2 w-2 -translate-x-1/2 -translate-y-1/2 rounded-full', i <= pos ? (index === null ? 'bg-fg-subtle/60' : 'bg-accent') : 'bg-line')}
            style={{ left: `${(i / (PDF_PRESETS.length - 1)) * 100}%` }} />
        ))}
        <span className={cn('absolute top-1/2 h-4 w-4 -translate-x-1/2 -translate-y-1/2 rounded-full shadow transition-[left]', index === null ? 'border-2 border-fg-subtle bg-panel' : 'bg-fg ring-2 ring-accent')}
          style={{ left: `${pct}%` }} />
      </div>
      <div className="relative mx-2 mt-1 h-4 text-[11px]">
        {PDF_PRESETS.map((p, i) => (
          <button key={p} onClick={() => onPick(p)} tabIndex={-1} style={{ left: `${(i / (PDF_PRESETS.length - 1)) * 100}%` }}
            className={cn('absolute top-0 whitespace-nowrap hover:text-fg', i === 0 ? '-translate-x-2' : i === PDF_PRESETS.length - 1 ? '-translate-x-[calc(100%-8px)]' : '-translate-x-1/2', index === i ? 'font-semibold text-fg' : 'text-fg-subtle')}>
            {PRESET_INFO[p].label}
          </button>
        ))}
      </div>
    </div>
  );
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-center gap-2">
      <span className="w-[68px] shrink-0 text-[11.5px] text-fg-muted">{label}</span>
      <div className="grid min-w-0 flex-1 items-center">{children}</div>
    </div>
  );
}

function Toggle({ checked, onChange, text }: { checked: boolean; onChange: (v: boolean) => void; text: string }) {
  return <label className="flex items-center gap-2 text-[12px] text-fg"><Switch checked={checked} onChange={onChange} label={text} />{text}</label>;
}
