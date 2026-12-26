import { useCallback, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import type { AgentModel, ModelCatalog } from '@archa/protocol';
import { Check, ChevronDown, Copy, Loader2, Search, Zap } from 'lucide-react';
import { cn } from './controls';
import { BrandMark, type Brand } from './settings/Logo';
import {
  browserStore, effectiveEffort, effortLabel, entriesOf, groupModels, loadPrefs, searchModels, selectable, triggerLabel,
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

type Slot = { status: 'loading' } | { status: 'ready'; catalog: ModelCatalog } | { status: 'error'; message: string };

/** Catalogs per agent: loaded when first needed (Rust caches them, so asking again is cheap). */
function useCatalogs(load: (agent: string, refresh: boolean) => Promise<ModelCatalog>) {
  const [slots, setSlots] = useState<Record<string, Slot>>({});
  const fetch = useCallback((agent: string, refresh = false) => {
    setSlots((s) => (s[agent]?.status === 'ready' ? s : { ...s, [agent]: { status: 'loading' } }));
    load(agent, refresh).then(
      (catalog) => setSlots((s) => ({ ...s, [agent]: { status: 'ready', catalog } })),
      (e: unknown) => setSlots((s) => ({ ...s, [agent]: { status: 'error', message: e instanceof Error ? e.message : String(e) } })),
    );
  }, [load]);
  return { slots, fetch };
}

export function ModelPicker({ agents, value, onChange, loadCatalog, className }: {
  agents: AgentChoice[];
  value: Pick;
  onChange: (next: Pick) => void;
  loadCatalog: (agent: string, refresh: boolean) => Promise<ModelCatalog>;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [railAgent, setRailAgent] = useState(value.agent);
  const [active, setActive] = useState(0);
  const [showUpdate, setShowUpdate] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const id = useId();
  const { slots, fetch } = useCatalogs(loadCatalog);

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
    for (const a of installed) fetch(a.id);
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
    if (e.key === 'Escape') { e.preventDefault(); close(); }
    else if (e.key === 'ArrowDown' && total) { e.preventDefault(); setActive((i) => (i + 1) % total); }
    else if (e.key === 'ArrowUp' && total) { e.preventDefault(); setActive((i) => (i + total - 1) % total); }
    else if (e.key === 'Enter' && total) { e.preventDefault(); pickRow(active); }
  };
  useEffect(() => { document.getElementById(`${id}-r${active}`)?.scrollIntoView({ block: 'nearest' }); }, [active, id, open]);

  const setEffort = (effort: string) => onChange({ ...value, effort });
  const levels = selected?.effortLevels ?? [];
  const effort = effectiveEffort(selected, value.effort);
  const stepEffort = (dir: 1 | -1) => {
    const i = levels.indexOf(effort);
    const next = levels[Math.min(levels.length - 1, Math.max(0, i + dir))];
    if (next) setEffort(next);
  };

  // Keep the remembered choice valid once the CLI's real list is known: a model that is gone or needs a
  // newer CLI falls back to the default model; effort and fast mode snap to what the model offers.
  useEffect(() => {
    if (!selectedCatalog?.installed || !value.model) return;
    if (!selected || selected.needsUpdate) { onChange({ ...value, model: '', effort: '', fast: false }); return; }
    const want = effectiveEffort(selected, value.effort);
    const fast = value.fast && selected.fastMode;
    if (want !== value.effort || fast !== value.fast) onChange({ ...value, effort: want, fast });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedCatalog, selected, value.model, value.effort, value.fast]);

  const triggerText = triggerLabel(selected, selected ? effort : '', value.fast, value.model);
  const slot = slots[railAgent];
  const railInfo = agents.find((a) => a.id === railAgent);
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
          <div className="flex items-center gap-2 border-b border-line px-3 py-2">
            <Search size={13} className="shrink-0 text-fg-subtle" />
            <input ref={search} value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Search all models and agents..." spellCheck={false}
              role="combobox" aria-expanded aria-controls={`${id}-list`} aria-activedescendant={total ? rowId(active) : undefined} aria-label="Search all models and agents"
              className="min-w-0 flex-1 bg-transparent text-[12px] text-fg outline-none placeholder:text-fg-subtle" />
          </div>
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
                <Notice title="Could not load models" body={slot.message} action="Retry" onAction={() => fetch(railAgent, true)} />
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
                            note={s.requiresUpdate ? undefined : it.model.fastMode ? 'Fast' : undefined} />
                        );
                      })}
                    </div>
                  ))}
                  {!sections.length && !showDefault && <div className="px-3 py-6 text-center text-[11.5px] text-fg-subtle">No matches</div>}
                  {!searching && slot?.status === 'ready' && slot.catalog.source === 'fallback' && slot.catalog.installed && (
                    <p className="px-2 pb-1 pt-2 text-[10.5px] leading-snug text-fg-subtle">{slot.catalog.note ?? 'Built-in model list: the CLI could not be asked.'}</p>
                  )}
                </>
              )}
            </div>
          </div>
          {selected && (levels.length > 0 || selected.fastMode) && (
            <div className="flex items-center gap-3 border-t border-line px-3 py-2.5">
              {levels.length > 0 && (
                <div className="min-w-0 flex-1">
                  <div role="slider" tabIndex={0} aria-label={`Effort for ${selected.label}`} aria-valuemin={0} aria-valuemax={levels.length - 1} aria-valuenow={Math.max(0, levels.indexOf(effort))} aria-valuetext={effortLabel(effort)}
                    onKeyDown={(e) => { if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') { e.preventDefault(); e.stopPropagation(); stepEffort(-1); } else if (e.key === 'ArrowRight' || e.key === 'ArrowUp') { e.preventDefault(); e.stopPropagation(); stepEffort(1); } }}
                    className="rounded-md outline-none focus-visible:ring-2 focus-visible:ring-accent">
                    <div className="flex items-center">
                      {levels.map((l, i) => (
                        <div key={l} className="flex min-w-0 flex-1 items-center first:flex-none last:flex-none">
                          {i > 0 && <div className={cn('h-px flex-1', levels.indexOf(effort) >= i ? 'bg-accent' : 'bg-line')} />}
                          <button type="button" tabIndex={-1} title={effortLabel(l)} onClick={() => setEffort(l)}
                            className={cn('h-3 w-3 shrink-0 rounded-full ring-2 transition-colors', l === effort ? 'bg-accent ring-accent/40' : levels.indexOf(effort) >= i ? 'bg-accent ring-transparent' : 'bg-panel-3 ring-line')} />
                        </div>
                      ))}
                    </div>
                    <div className="mt-1 flex justify-between text-[10px] text-fg-subtle">
                      {levels.map((l) => <span key={l} className={cn(l === effort && 'font-medium text-fg')}>{effortLabel(l)}</span>)}
                    </div>
                  </div>
                </div>
              )}
              {selected.fastMode && (
                <button type="button" aria-pressed={value.fast} title="Fast mode: faster output on this model, billed at a higher rate" onClick={() => onChange({ ...value, fast: !value.fast })}
                  className={cn('flex h-7 shrink-0 items-center gap-1 rounded-lg px-2 text-[11px] ring-1 transition-colors', value.fast ? 'bg-accent-soft text-fg ring-accent/50' : 'text-fg-muted ring-line hover:bg-panel-3')}>
                  <Zap size={11} />Fast
                </button>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

function Row({ id, title, detail, note, icon, selected, active, disabled, onPick, onHover }: {
  id?: string | undefined; title: string; detail?: string | undefined; note?: string | undefined; icon?: React.ReactNode; selected: boolean; active?: boolean; disabled?: boolean;
  onPick: () => void; onHover?: () => void;
}) {
  return (
    <button id={id} type="button" role="option" aria-selected={selected} aria-disabled={disabled} tabIndex={-1} disabled={disabled} onMouseEnter={onHover} onClick={onPick}
      className={cn('flex w-full items-start gap-2 rounded-lg px-2 py-1.5 text-left', active && !disabled && 'bg-accent-soft', disabled && 'cursor-not-allowed')}>
      {icon && <span className="mt-[3px] flex shrink-0">{icon}</span>}
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-1.5">
          <span className={cn('truncate text-[12px]', selected || active ? 'font-medium text-fg' : 'text-fg-muted')}>{title}</span>
          {note && <span className="shrink-0 rounded bg-panel px-1 py-px text-[9.5px] text-fg-subtle">{note}</span>}
        </span>
        {detail && <span className="block truncate text-[10.5px] text-fg-subtle">{detail}</span>}
      </span>
      <Check size={12} className={cn('mt-[3px] shrink-0 text-accent-fg', !selected && 'invisible')} />
    </button>
  );
}

function Notice({ title, body, action, onAction }: { title: string; body: string; action?: string; onAction?: () => void }) {
  return (
    <div className="px-3 py-6 text-[11.5px]">
      <div className="font-medium text-fg">{title}</div>
      <p className="mt-1 leading-snug text-fg-subtle">{body}</p>
      {action && <button type="button" onClick={onAction} className="mt-2 rounded-md bg-panel px-2 py-1 text-fg hover:bg-panel-3">{action}</button>}
    </div>
  );
}

/** Update guidance only: shows the command, never runs it. */
function UpdateHint({ command, label, copied, onCopied }: { command: string | undefined; label: string; copied: boolean; onCopied: () => void }) {
  return (
    <div className="mx-1 mb-1 rounded-lg bg-panel px-2.5 py-2 text-[11px] text-fg-muted">
      {command ? (
        <>
          <div>Run this in a terminal to update {label}:</div>
          <div className="mt-1 flex items-center gap-2">
            <code className="min-w-0 flex-1 truncate rounded bg-panel-3 px-1.5 py-0.5 font-mono text-[11px] text-fg">{command}</code>
            <button type="button" title="Copy command" onClick={() => { void navigator.clipboard?.writeText(command).then(onCopied, () => {}); }}
              className="flex h-6 shrink-0 items-center gap-1 rounded-md px-1.5 hover:bg-panel-3">{copied ? <Check size={11} /> : <Copy size={11} />}{copied ? 'Copied' : 'Copy'}</button>
          </div>
        </>
      ) : <div>Update {label} with its own installer, then reopen this list.</div>}
      <div className="mt-1 text-fg-subtle">ArchaDev never updates a CLI for you.</div>
    </div>
  );
}
