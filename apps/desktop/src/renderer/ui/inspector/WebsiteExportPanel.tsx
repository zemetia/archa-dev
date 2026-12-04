import { useEffect, useMemo, useState } from 'react';
import { Download, Eye } from 'lucide-react';
import { pageBaseName } from '@archa/formats';
import type { WebsiteSettings } from '@archa/protocol';
import { allPages } from '../../lib/pdf-export';
import { loadWebsiteSettings, previewWebsite, saveWebsiteSettings, startWebsiteExport, websitePagesFor } from '../../lib/website-export';
import { useStore } from '../../lib/store';
import { Button, Segmented, Switch } from '../controls';

/*
 * Website settings inline in Design → Export (blueprint RENDERING/06): scope (Selected / All with
 * frame → grouped-page count), optimization/packaging toggles, Preview and Export website. Settings
 * are remembered per document; exports run in the background (PdfJobsStack shows progress).
 */

export function WebsiteExportPanel({ ids: selection }: { ids: string[] }) {
  const doc = useStore((s) => s.doc);
  const rev = useStore((s) => s.rev);
  const exportScopeOverride = useStore((s) => s.exportScopeOverride);
  const exportRequestSeq = useStore((s) => s.exportRequestSeq);
  const docKey = doc?.meta.id;
  const resolveSettings = (): WebsiteSettings | null => {
    if (!doc) return null;
    const loaded = loadWebsiteSettings(doc);
    const pages = exportScopeOverride ?? (selection.length === 0 && loaded.pages === 'selection' ? 'all' : loaded.pages);
    return pages === loaded.pages ? loaded : { ...loaded, pages };
  };
  const [s, setS] = useState<WebsiteSettings | null>(resolveSettings);
  const [starting, setStarting] = useState(false);

  // Reload only when the document changes, not on every edit.
  useEffect(() => {
    setS(resolveSettings());
  }, [docKey]);
  useEffect(() => {
    if (exportScopeOverride) setS((prev) => (prev ? { ...prev, pages: exportScopeOverride } : prev));
  }, [exportRequestSeq, exportScopeOverride]);
  useEffect(() => {
    if (selection.length === 0) setS((prev) => (prev && prev.pages === 'selection' ? { ...prev, pages: 'all' } : prev));
  }, [selection.length]);

  const effective = useMemo(() => {
    if (!s) return null;
    const pages = exportScopeOverride ?? (selection.length === 0 && s.pages === 'selection' ? 'all' : s.pages);
    return pages === s.pages ? s : { ...s, pages };
  }, [s, exportScopeOverride, selection.length]);

  const ids = useMemo(() => (doc && effective ? websitePagesFor(doc, effective, selection) : []), [doc, rev, effective, selection]);
  const frameCount = Array.isArray(ids) ? ids.length : 0;
  const pageCount = useMemo(() => {
    if (!doc || !Array.isArray(ids)) return 0;
    const groups = new Set<string>();
    for (const id of ids) {
      const n = doc.get(id);
      if (n) groups.add(pageBaseName(n.name));
    }
    return groups.size;
  }, [doc, rev, ids]);

  if (!doc || !effective) return null;
  const change = (patch: Partial<WebsiteSettings>) => {
    const next = { ...effective, ...patch };
    setS(next);
    if (patch.pages !== undefined && exportScopeOverride) useStore.setState({ exportScopeOverride: null });
    saveWebsiteSettings(doc, next);
  };

  const run = async (fn: (nodeIds: string[], settings: WebsiteSettings) => Promise<void>) => {
    if (!Array.isArray(ids) || !ids.length || starting) return;
    setStarting(true);
    try { await fn(ids, effective); } finally { setStarting(false); }
  };

  return (
    <div className="mt-2">
      <div className="space-y-2">
        <Segmented value={effective.pages} onChange={(v) => change({ pages: v })} options={[
          { value: 'selection', label: `Selected${selection.length ? ` · ${selection.length}` : ''}`, title: selection.length ? 'The selected frames' : 'Select one or more frames to export selection', disabled: !selection.length },
          { value: 'all', label: `All · ${allPages(doc).length}`, title: 'Every frame on the canvas, in reading order' },
        ]} />
        {typeof ids === 'string'
          ? <p className="text-[11.5px] text-fg-subtle">{ids}</p>
          : <p className="text-[11.5px] text-fg-subtle">{frameCount} {frameCount === 1 ? 'frame' : 'frames'} → {pageCount} {pageCount === 1 ? 'page' : 'pages'}</p>}
      </div>

      <div className="mt-3 space-y-2">
        <Toggle checked={effective.optimizeImages} onChange={(v) => change({ optimizeImages: v })} text="Optimize images" />
        <Toggle checked={effective.localFonts} onChange={(v) => change({ localFonts: v })} text="Include fonts" />
        <Toggle checked={effective.zip} onChange={(v) => change({ zip: v })} text="Also .zip" />
        <Toggle checked={effective.openAfter} onChange={(v) => change({ openAfter: v })} text="Open in browser when done" />
      </div>

      <div className="mt-3 flex gap-2">
        <Button variant="secondary" disabled={!frameCount || starting} onClick={() => void run(previewWebsite)}>
          <Eye size={13} />Preview
        </Button>
        <Button variant="primary" disabled={!frameCount || starting} onClick={() => void run(startWebsiteExport)} className="flex-1">
          <Download size={13} />Export website
        </Button>
      </div>
      <p className="mt-2 text-[11px] leading-relaxed text-fg-subtle">
        HTML + CSS per page, pictures and fonts in assets/. Non-HTML shapes export as SVG.
      </p>
    </div>
  );
}

function Toggle({ checked, onChange, text }: { checked: boolean; onChange: (v: boolean) => void; text: string }) {
  return <label className="flex cursor-pointer select-none items-center gap-2 text-[12px] text-fg"><Switch checked={checked} onChange={onChange} label={text} />{text}</label>;
}
