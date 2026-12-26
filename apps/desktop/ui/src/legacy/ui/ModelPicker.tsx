import { useCallback, useEffect, useId, useMemo, useRef, useState, useSyncExternalStore, type KeyboardEvent } from 'react';
import type { AgentModel, ModelCatalog } from '@archa/protocol';
import { ChevronDown, Loader2, RefreshCw } from 'lucide-react';
import { cn } from './controls';
import { BrandMark, type Brand } from './settings/Logo';
import { createCatalogStore, type CatalogLoader } from './catalog-store';
import { EffortSlider, FastToggle, Notice, Row, SearchBox, UpdateHint } from './ModelPickerParts';
import {
  browserStore, droppedModelNotice, effectiveEffort, entriesOf, FAST_NOTE, freshnessLine, groupModels, listKey, loadPrefs, refreshTitle, searchModels, selectable, triggerLabel,
  type PickerEntry,
} from './model-picker-logic';

/*
 * One searchable popover for agent + model + effort (replaces the separate agent and model dropdowns).
 * Top: search across every agent's models. Left: a rail with one icon per agent CLI. Right: that agent's
 * models (checkmark on the selected one; models the installed CLI is too old for are dim under a
 * "Requires <CLI> x.y.z+" heading with an Update hint). Bottom: effort steps for the selected model and,
 * when the model has one, a fast-mode toggle. Keyboard: type to search, arrows + Enter pick, Esc closes.
 */

export type AgentChoice = { id: string; label: string; available: boolean; error?: string };
export type Pick = { agent: string; model: string; effort: string; fast: boolean };

const BRAND: Record<string, Brand> = { claude: 'claude', agy: 'agy', codex: 'codex' };
const DOT: Record<string, string> = { claude: 'bg-claude', agy: 'bg-agy', codex: 'bg-codex' };

/** The agent's logo (a dot for agents without one); dimmed when its CLI is not installed. */
export const AgentIcon = ({ agent, dim, size = 14 }: { agent: string; dim?: boolean; size?: number }) => {
  const brand = BRAND[agent];
  if (brand) return <BrandMark brand={brand} size={size} className={cn(dim && 'opacity-40 grayscale')} />;
  return <span className={cn('h-2 w-2 shrink-0 rounded-full', DOT[agent] ?? 'bg-fg-subtle', dim && 'opacity-40')} />;
};

/** Catalogs per agent, from a store that fetches only on first need, explicit refresh or old age. */
function useCatalogs(load: CatalogLoader) {
  const [store] = useState(() => createCatalogStore(load));
  store.setLoader(load);
  const slots = useSyncExternalStore(store.subscribe, store.getSnapshot);
  return { slots, store };
}

export function ModelPicker({ agents, value, onChange, loadCatalog, className }: {
  agents: AgentChoice[];
  value: Pick;
  onChange: (next: Pick) => void;
  loadCatalog: CatalogLoader;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [railAgent, setRailAgent] = useState(value.agent);
  const [active, setActive] = useState(0);
  const [showUpdate, setShowUpdate] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const id = useId();
  const { slots, store } = useCatalogs(loadCatalog);
  const fetch = store.ensure;

  const installed = agents.filter((a) => a.available && !a.error);
  const labelOf = (agent: string) => agents.find((a) => a.id === agent)?.label ?? agent;
  const selectedSlot = slots[value.agent];
  const selectedCatalog = selectedSlot?.status === 'ready' ? selectedSlot.catalog : undefined;
  const selected: AgentModel | undefined = selectedCatalog?.models.find((m) => m.id === value.model);

  // The trigger shows the selected model's name, so its agent's catalog is needed before the picker opens.
  const usable = agents.find((a) => a.id === value.agent)?.available;
  useEffect(() => { if (usable) fetch(value.agent); }, [usable, value.agent, fetch]);

  const openPicker = () => {
    setQuery('');
    setRailAgent(value.agent);
    setShowUpdate(null);
    for (const a of installed) fetch(a.id, { maxAgeMs: 60_000 });
    setOpen(true);
  };
  const close = useCallback((refocus = true) => { setOpen(false); if (refocus) trigger.current?.focus(); }, []);

  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => { if (!root.current?.contains(e.target as Node)) setOpen(false); };
    window.addEventListener('pointerdown', away, true);
    search.current?.focus();
    return () => window.removeEventListener('pointerdown', away, true);
  }, [open]);

  const searching = query.trim().length > 0;
  const entries: PickerEntry[] = useMemo(() => {
    const pool = searching ? installed.map((a) => a.id) : [railAgent];
    return pool.flatMap((agent) => {
      const slot = slots[agent];
      return slot?.status === 'ready' ? entriesOf(slot.catalog, labelOf(agent)) : [];
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [slots, searching, railAgent, agents]);
  const sections = useMemo(() => groupModels(searchModels(entries, query)), [entries, query]);
  const rows = useMemo(() => selectable(sections), [sections]);
  const showDefault = !searching && slots[railAgent]?.status === 'ready' && installed.some((a) => a.id === railAgent);
  // Row 0 is "Default model" when shown; the model rows follow.
  const total = rows.length + (showDefault ? 1 : 0);
  useEffect(() => { setActive(0); }, [query, railAgent, open]);

  const pickModel = (agent: string, model: AgentModel | null) => {
    if (!model) { onChange({ agent, model: '', effort: '', fast: false }); close(); return; }
    const prefs = loadPrefs(browserStore(), agent, model.id);
    onChange({ agent, model: model.id, effort: effectiveEffort(model, prefs.effort), fast: prefs.fast && model.fastMode });
    close();
  };
  const pickRow = (i: number) => {
    if (showDefault) { if (i === 0) pickModel(railAgent, null); else { const r = rows[i - 1]; if (r) pickModel(r.agent, r.model); } }
    else { const r = rows[i]; if (r) pickModel(r.agent, r.model); }
  };

  const onKey = (e: KeyboardEvent) => {
    e.stopPropagation();
    const act = listKey(e.key, active, total);
    if (!act) return;
    e.preventDefault();
    setActive(act.active);
    if (act.close) close();
    else if (act.pick) pickRow(act.active);
  };
  useEffect(() => { document.getElementById(`${id}-r${active}`)?.scrollIntoView({ block: 'nearest' }); }, [active, id, open]);

  const setEffort = (effort: string) => onChange({ ...value, effort });
  const levels = selected?.effortLevels ?? [];
  const effort = effectiveEffort(selected, value.effort);

  // Keep the remembered choice valid once the CLI's real list is known: a model that is gone or needs a
  // newer CLI falls back to the default model; effort and fast mode snap to what the model offers.
  useEffect(() => {
    if (!selectedCatalog?.installed || !value.model) return;
    if (!selected || selected.needsUpdate) {
      setNotice(droppedModelNotice(selected, value.model, labelOf(value.agent)));
      onChange({ ...value, model: '', effort: '', fast: false });
      return;
    }
    const want = effectiveEffort(selected, value.effort);
    const fast = value.fast && selected.fastMode;
    if (want !== value.effort || fast !== value.fast) onChange({ ...value, effort: want, fast });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedCatalog, selected, value.model, value.effort, value.fast]);

  const triggerText = triggerLabel(selected, selected ? effort : '', value.fast, value.model);
  const slot = slots[railAgent];
  const railInfo = agents.find((a) => a.id === railAgent);
  const railCatalog = slot?.status === 'ready' ? slot.catalog : undefined;
  const fresh = railCatalog ? freshnessLine(railCatalog, labelOf(railAgent), Date.now()) : null;
  const rowId = (i: number) => `${id}-r${i}`;
  let rowIndex = showDefault ? 1 : 0;

  return (
    <div ref={root} className={cn('relative min-w-0', className)}>
      <button ref={trigger} type="button" title="Agent, model and effort" aria-label="Agent, model and effort" aria-haspopup="dialog" aria-expanded={open}
        onClick={() => (open ? close(false) : openPicker())}
        onKeyDown={(e) => { if (!open && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { e.preventDefault(); e.stopPropagation(); openPicker(); } }}
        className={cn('flex h-7 w-full min-w-0 items-center gap-1.5 rounded-md px-1.5 text-[11.5px] text-fg-muted outline-none transition-colors hover:bg-panel-3 hover:text-fg focus-visible:ring-2 focus-visible:ring-accent', open && 'bg-panel-3 text-fg')}>
        <AgentIcon agent={value.agent} dim={!usable} />
        <span className="min-w-0 flex-1 truncate text-left">{triggerText}</span>
        {selectedSlot?.status === 'loading' ? <Loader2 size={11} className="shrink-0 animate-spin" /> : <ChevronDown size={11} className={cn('shrink-0 text-fg-subtle transition-transform', open && 'rotate-180')} />}
      </button>
      {open && (
        <div role="dialog" aria-label="Choose agent, model and effort" onKeyDown={onKey}
          className="absolute bottom-full left-0 z-50 mb-1.5 flex w-[min(310px,calc(100vw-24px))] flex-col overflow-hidden rounded-xl border border-line bg-panel-2 shadow-2xl shadow-black/50">
          {notice && (
            <div role="status" className="flex items-start gap-2 border-b border-line bg-warn/10 px-3 py-1.5 text-[11px] text-warn">
              <span className="min-w-0 flex-1">{notice}</span>
              <button type="button" aria-label="Dismiss" onClick={() => setNotice(null)} className="shrink-0 text-fg-muted hover:text-fg">×</button>
            </div>
          )}
          <SearchBox value={query} onChange={setQuery} listId={`${id}-list`} activeId={total ? rowId(active) : undefined} inputRef={search} />
          <div className="flex min-h-0">
            <div className="flex w-11 shrink-0 flex-col items-center gap-1 border-r border-line py-2" role="tablist" aria-orientation="vertical" aria-label="Agents">
              {agents.map((a) => (
                <button key={a.id} type="button" role="tab" aria-selected={!searching && a.id === railAgent} title={a.available && !a.error ? a.label : `${a.label}: ${a.error ? 'failed to run' : 'not installed'}`}
                  onClick={() => { setQuery(''); setRailAgent(a.id); if (a.available && !a.error) fetch(a.id); search.current?.focus(); }}
                  className={cn('flex h-8 w-8 items-center justify-center rounded-lg transition-colors hover:bg-panel-3', !searching && a.id === railAgent && 'bg-accent-soft ring-1 ring-accent/40')}>
                  <AgentIcon agent={a.id} dim={!a.available || !!a.error} size={16} />
                </button>
              ))}
            </div>
            <div id={`${id}-list`} role="listbox" aria-label="Models" className="h-[250px] min-w-0 flex-1 overflow-y-auto p-1">
              {!searching && railInfo && (!railInfo.available || railInfo.error) ? (
                <Notice title={railInfo.error ? `${railInfo.label} failed to run` : `${railInfo.label} is not installed`}
                  body={railInfo.error ?? 'Install its CLI and it shows up here; the other agents keep working.'} />
              ) : slot?.status === 'error' && !searching ? (
                <Notice title="Could not load models" body={slot.message} action="Retry" onAction={() => fetch(railAgent, { refresh: true })} />
              ) : (slot === undefined || slot.status === 'loading') && !searching ? (
                <div className="flex items-center gap-2 px-3 py-6 text-[11.5px] text-fg-subtle"><Loader2 size={13} className="animate-spin" />Loading models…</div>
              ) : (
                <>
                  {showDefault && (
                    <Row id={rowId(0)} active={active === 0} selected={value.agent === railAgent && value.model === ''} onHover={() => setActive(0)} onPick={() => pickModel(railAgent, null)}
                      title="Default model" detail="Whatever the CLI is set to use" />
                  )}
                  {sections.map((s) => (
                    <div key={s.key} className={cn(s.requiresUpdate && 'opacity-60')}>
                      {s.title && !searching && (
                        <div className="flex items-center gap-2 px-2 pb-1 pt-2 text-[10.5px] font-semibold uppercase tracking-wide text-fg-subtle">
                          <span className="min-w-0 flex-1 truncate">{s.title}</span>
                          {s.requiresUpdate && (
                            <button type="button" onClick={() => { setShowUpdate((k) => (k === s.key ? null : s.key)); setCopied(false); }}
                              className="shrink-0 rounded-md bg-panel px-1.5 py-0.5 text-[10px] font-medium normal-case tracking-normal text-fg hover:bg-panel-3">Update</button>
                          )}
                        </div>
                      )}
                      {s.requiresUpdate && showUpdate === s.key && (
                        <UpdateHint command={slots[s.items[0]?.agent ?? '']?.status === 'ready' ? (slots[s.items[0]!.agent] as { catalog: ModelCatalog }).catalog.updateCommand : undefined}
                          label={s.items[0]?.agentLabel ?? ''} copied={copied} onCopied={() => setCopied(true)} />
                      )}
                      {s.items.map((it) => {
                        const i = s.requiresUpdate ? -1 : rowIndex++;
                        return (
                          <Row key={`${it.agent}:${it.model.id}`} id={i >= 0 ? rowId(i) : undefined} disabled={s.requiresUpdate} active={i >= 0 && active === i}
                            selected={value.agent === it.agent && value.model === it.model.id} onHover={() => i >= 0 && setActive(i)} onPick={() => pickModel(it.agent, it.model)}
                            icon={searching ? <AgentIcon agent={it.agent} size={13} /> : undefined} title={it.model.label} detail={it.model.description ?? (it.model.label !== it.model.id ? it.model.id : undefined)}
                            note={s.requiresUpdate ? undefined : it.model.fastMode ? 'Fast' : undefined} noteTitle={FAST_NOTE} />
                        );
                      })}
                    </div>
                  ))}
                  {!sections.length && !showDefault && <div className="px-3 py-6 text-center text-[11.5px] text-fg-subtle">No matches</div>}
                </>
              )}
            </div>
          </div>
          {!searching && fresh && (
            <div className={cn('flex items-start gap-2 border-t border-line px-3 py-1.5 text-[10.5px] leading-snug', fresh.warn ? 'text-warn' : 'text-fg-subtle')}>
              <span className="min-w-0 flex-1">{fresh.text}</span>
              <button type="button" title={refreshTitle(railCatalog, labelOf(railAgent))} aria-label={refreshTitle(railCatalog, labelOf(railAgent))} onClick={() => fetch(railAgent, { refresh: true })}
                className="shrink-0 rounded p-0.5 text-fg-muted hover:bg-panel-3 hover:text-fg"><RefreshCw size={11} className={cn(slot?.status === 'ready' && slot.refreshing && 'animate-spin')} /></button>
            </div>
          )}
          {selected && (levels.length > 0 || selected.fastMode) && (
            <div className="border-t border-line">
            <div className="flex items-center gap-3 px-3 py-2.5">
              {levels.length > 0 && (
                <div className="min-w-0 flex-1">
                  <EffortSlider label={selected.label} levels={levels} value={effort} onChange={setEffort} />
                </div>
              )}
              {selected.fastMode && <FastToggle on={value.fast} onToggle={() => onChange({ ...value, fast: !value.fast })} />}
            </div>
            {selected.fastMode && value.fast && <p className="px-3 pb-2 text-[10.5px] leading-snug text-fg-subtle">{FAST_NOTE}</p>}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
