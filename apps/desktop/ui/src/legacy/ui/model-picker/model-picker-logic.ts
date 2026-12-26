import type { AgentModel, ModelCatalog } from '@archa/protocol';
import {
  DEFAULT_EFFORT_LABELS,
  dotCenters,
  effortLabel,
  fillShare,
  levelAtFraction,
  levelAtPointer,
  sliderKey,
} from '../effort-control';

export {
  DEFAULT_EFFORT_LABELS as EFFORT_LABEL,
  dotCenters,
  effortLabel,
  fillShare,
  levelAtFraction,
  levelAtPointer,
  sliderKey,
};

/* Pure logic of the model picker (search, grouping, remembered choices), kept out of the component so it is testable. */

export type PickerEntry = { agent: string; agentLabel: string; model: AgentModel };

export type PickerSection = {
  key: string;
  title: string | null;
  /** Models the installed CLI is too old for: shown dim, not selectable, with an Update hint. */
  requiresUpdate: boolean;
  minVersion?: string;
  items: PickerEntry[];
};

const norm = (s: string) => s.toLowerCase().replace(/[\s_-]+/g, ' ').trim();

/** Models matching every word of `query` in their label, id, description or agent name; no query keeps all. */
export function searchModels(entries: PickerEntry[], query: string): PickerEntry[] {
  const words = norm(query).split(' ').filter(Boolean);
  if (words.length === 0) return entries;
  return entries.filter((e) => {
    const hay = norm(`${e.model.label} ${e.model.id} ${e.model.description ?? ''} ${e.agentLabel} ${e.agent}`);
    return words.every((w) => hay.includes(w));
  });
}

/** Newest first: "2.1.354" sorts before "2.1.280". */
const byVersionDesc = (a: string, b: string): number => {
  const pa = a.split('.').map((n) => Number.parseInt(n, 10) || 0);
  const pb = b.split('.').map((n) => Number.parseInt(n, 10) || 0);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const d = (pb[i] ?? 0) - (pa[i] ?? 0);
    if (d !== 0) return d;
  }
  return 0;
};

/**
 * Sections of the list: usable models (recommended, then more), then one dim section per minimum CLI
 * version the installed CLI does not reach ("Requires Claude Code 2.1.354+").
 */
export function groupModels(entries: PickerEntry[]): PickerSection[] {
  const usable = entries.filter((e) => !e.model.needsUpdate);
  const sections: PickerSection[] = [];
  const main = usable.filter((e) => e.model.group === 'main');
  const more = usable.filter((e) => e.model.group !== 'main');
  if (main.length) sections.push({ key: 'main', title: more.length ? 'Recommended' : null, requiresUpdate: false, items: main });
  if (more.length) sections.push({ key: 'more', title: 'More models', requiresUpdate: false, items: more });
  const stale = entries.filter((e) => e.model.needsUpdate);
  const versions = [...new Set(stale.map((e) => e.model.minCliVersion ?? ''))].sort(byVersionDesc);
  for (const v of versions) {
    const items = stale.filter((e) => (e.model.minCliVersion ?? '') === v);
    const first = items[0];
    if (!first) continue;
    sections.push({
      key: `update:${v}`,
      title: v ? `Requires ${first.agentLabel} ${v}+` : `Requires a newer ${first.agentLabel}`,
      requiresUpdate: true,
      ...(v ? { minVersion: v } : {}),
      items,
    });
  }
  return sections;
}

/** Entries of the models a catalog offers. */
export const entriesOf = (catalog: ModelCatalog, agentLabel: string): PickerEntry[] =>
  catalog.models.map((model) => ({ agent: catalog.agent, agentLabel, model }));

/** Rows the keyboard can land on, in display order. */
export const selectable = (sections: PickerSection[]): PickerEntry[] =>
  sections.filter((s) => !s.requiresUpdate).flatMap((s) => s.items);

/** Effort to use for `model`: the remembered one if the model still offers it, else the model's default. */
export function effectiveEffort(model: AgentModel | undefined, remembered: string | null | undefined): string {
  if (!model || model.effortLevels.length === 0) return '';
  if (remembered && model.effortLevels.includes(remembered)) return remembered;
  if (model.defaultEffort && model.effortLevels.includes(model.defaultEffort)) return model.defaultEffort;
  return model.effortLevels[0] ?? '';
}

/** Text of the composer button: "Sonnet 5.5 Med". */
export function triggerLabel(model: AgentModel | undefined, effort: string, fast: boolean, fallbackModel: string): string {
  const name = model?.label ?? (fallbackModel || 'Default');
  const parts = [name];
  if (effort) parts.push(effortLabel(effort));
  if (fast && model?.fastMode) parts.push('Fast');
  return parts.join(' ');
}

/* Remembered choices: last agent, last model per agent, effort and fast mode per model. */

export type KV = { get(key: string): string | null; set(key: string, value: string): void };

export const browserStore = (): KV => ({
  get: (k) => {
    try {
      return localStorage.getItem(k);
    } catch {
      return null;
    }
  },
  set: (k, v) => {
    try {
      localStorage.setItem(k, v);
    } catch {
      /* storage blocked: the choice lasts this session */
    }
  },
});

export const keys = {
  agent: 'archa.chatAgent',
  model: (agent: string) => `archa.chatModel.${agent}`,
  effort: (agent: string, model: string) => `archa.chatEffort.${agent}.${model}`,
  fast: (agent: string, model: string) => `archa.chatFast.${agent}.${model}`,
};

export const loadPrefs = (kv: KV, agent: string, model: string) => ({
  effort: kv.get(keys.effort(agent, model)),
  fast: kv.get(keys.fast(agent, model)) === '1',
});

export function savePick(kv: KV, pick: { agent: string; model: string; effort: string; fast: boolean }): void {
  kv.set(keys.agent, pick.agent);
  kv.set(keys.model(pick.agent), pick.model);
  if (pick.model) {
    kv.set(keys.effort(pick.agent, pick.model), pick.effort);
    kv.set(keys.fast(pick.agent, pick.model), pick.fast ? '1' : '0');
  }
}

/* Freshness of a catalog and what refreshing it means, said honestly. */

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

/** "just now", "5 hours ago", "24 days ago". */
export function ageLabel(thenMs: number, nowMs: number): string {
  const d = Math.max(0, nowMs - thenMs);
  if (d < HOUR) return 'just now';
  if (d < DAY) {
    const h = Math.floor(d / HOUR);
    return `${h} hour${h === 1 ? '' : 's'} ago`;
  }
  const n = Math.floor(d / DAY);
  return `${n} day${n === 1 ? '' : 's'} ago`;
}

/** One line under the list: where the models came from and how old that is. `warn` marks a stale list. */
export function freshnessLine(c: ModelCatalog, agentLabel: string, nowMs: number): { text: string; warn: boolean } | null {
  if (!c.installed) return null;
  if (c.source === 'fallback') return { text: c.note ?? 'Built-in model list: the CLI could not be asked.', warn: true };
  if (c.fetchedAtMs === undefined) return { text: `Asked ${agentLabel} just now.`, warn: false };
  const age = ageLabel(c.fetchedAtMs, nowMs);
  if (c.stale) {
    return {
      text: `${agentLabel}'s saved list, updated ${age}: may be out of date. ${agentLabel} refreshes it when it runs.`,
      warn: true,
    };
  }
  return { text: `${agentLabel}'s saved list, updated ${age}.`, warn: false };
}

/** Tooltip of the refresh button: names exactly what is refreshed. */
export function refreshTitle(c: ModelCatalog | undefined, agentLabel: string): string {
  if (c?.source === 'cli' && c.fetchedAtMs !== undefined) {
    return `Re-read ${agentLabel}'s saved model list. This does not make ${agentLabel} update it: it refreshes itself when it runs.`;
  }
  if (c?.source === 'cli') return `Ask ${agentLabel} for its models again`;
  return `Try ${agentLabel} again`;
}

/** Why a remembered model was dropped, for the notice shown when the picker falls back to the default. */
export function droppedModelNotice(model: AgentModel | undefined, id: string, agentLabel: string): string {
  if (model?.needsUpdate) {
    return `${model.label} needs ${agentLabel} ${model.minCliVersion ?? 'a newer version'}+, so the default model is used.`;
  }
  return `${id} is no longer offered by ${agentLabel}, so the default model is used.`;
}

export const FAST_NOTE = 'Fast mode is requested, not guaranteed: your plan or organisation policy may ignore it without saying so.';

/* Keyboard of the list: arrows move (wrapping), Enter picks, Escape closes. */

export type KeyAction = { active: number; pick?: true; close?: true } | null;

export function listKey(key: string, active: number, total: number): KeyAction {
  if (key === 'Escape') return { active, close: true };
  if (total === 0) return null;
  if (key === 'ArrowDown') return { active: (active + 1) % total };
  if (key === 'ArrowUp') return { active: (active + total - 1) % total };
  if (key === 'Enter') return { active, pick: true };
  return null;
}

/* Choosing never closes the popover: only Esc, a click outside or the trigger do. */

export type PickValue = { agent: string; model: string; effort: string; fast: boolean };

export function createPickerActions(deps: { value: PickValue; onChange: (next: PickValue) => void; kv: KV; close: () => void }) {
  const { value, onChange, kv } = deps;
  return {
    /** Picks a model (null: the CLI's default model); its remembered effort and fast mode come with it. */
    pickModel(agent: string, model: AgentModel | null) {
      if (!model) {
        onChange({ agent, model: '', effort: '', fast: false });
        return;
      }
      const prefs = loadPrefs(kv, agent, model.id);
      onChange({ agent, model: model.id, effort: effectiveEffort(model, prefs.effort), fast: prefs.fast && model.fastMode });
    },
    setEffort(effort: string) {
      onChange({ ...value, effort });
    },
    toggleFast() {
      onChange({ ...value, fast: !value.fast });
    },
  };
}
