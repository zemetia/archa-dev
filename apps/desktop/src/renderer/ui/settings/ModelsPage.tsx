import { useEffect, useMemo, useState, type ReactNode } from 'react';
import { Brain, Check, CircleAlert, ImagePlus, KeyRound, Loader2, MessageSquareText, RefreshCw, Trash2 } from 'lucide-react';
import { CAPABILITIES, CAPABILITY_LABEL, type Capability, type ModelInfo, type ProviderStatus, type ProviderTestResult } from '@archa/protocol';
import { loadProviders, toast, useStore } from '../../lib/store';
import { Button, cn, TextInput } from '../controls';
import { Combobox } from '../Combobox';
import { Dropdown } from '../Dropdown';
import { BrandTile, type Brand } from './Logo';
import { call, Chip, copyText, Field, Notice, PageHeader, SectionTitle } from './kit';

/*
 * Settings → Model APIs (blueprint AI_PROVIDERS/02): aggregator keys (OS keychain, never shown again)
 * and, per capability, the provider + model that serves it. A new provider adapter shows up here
 * without changes to this page.
 */

const BRANDS: Partial<Record<string, Brand>> = { openrouter: 'openrouter' };

const CAP_COPY: Record<Capability, { icon: ReactNode; blurb: string }> = {
  llm: { icon: <MessageSquareText size={15} />, blurb: 'Text model for direct completions (ai.complete) — prompts, copy, summaries. Chat agents keep using their own CLIs.' },
  image: { icon: <ImagePlus size={15} />, blurb: 'Draws new pictures. Agents call it with the generate_image tool; the result lands on the canvas as an image layer.' },
  decision: { icon: <Brain size={15} />, blurb: 'A router / judge model that picks between options (ai.decide). Nothing in the app calls it yet — it will choose agents for tasks and judge variants.' },
};

export function ModelsPage() {
  const data = useStore((s) => s.providers);
  useEffect(() => { void loadProviders(); }, []);

  return (
    <>
      <PageHeader title="Model APIs"
        description="Call AI models directly with an API key, next to the agent CLIs. Add a provider key, then choose which provider and model does each job." />
      {!data ? (
        <div className="flex items-center gap-2 text-[12px] text-fg-muted"><Loader2 size={14} className="animate-spin" />Loading…</div>
      ) : (
        <div className="space-y-6">
          <div>
            <SectionTitle>Providers</SectionTitle>
            <div className="space-y-2">{data.providers.map((p) => <ProviderCard key={p.id} provider={p} vault={data.vault} />)}</div>
          </div>
          {CAPABILITIES.map((c) => <CapabilityCard key={c} capability={c} providers={data.providers.filter((p) => p.capabilities.includes(c))} setting={data.settings[c]} />)}
          <Notice>Keys are kept in {data.vault} and never written to a project, a settings file or a log. API calls go straight from this computer to the provider.</Notice>
        </div>
      )}
    </>
  );
}

function ProviderCard({ provider: p, vault }: { provider: ProviderStatus; vault: string }) {
  const [key, setKey] = useState('');
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<ProviderTestResult | null>(null);
  const brand = BRANDS[p.id];

  const save = () => call(setBusy, async (c) => {
    await c.call('providers.setKey', { provider: p.id, key: key.trim() });
    setKey('');
    setResult(null);
    toast(`${p.name} key saved`);
  });
  const remove = () => call(setBusy, async (c) => {
    await c.call('providers.setKey', { provider: p.id, key: null });
    setResult(null);
    toast(`${p.name} key removed`);
  });
  const test = () => call(setBusy, async (c) => { setResult(await c.call('providers.test', { provider: p.id, ...(key.trim() ? { key: key.trim() } : {}) })); });

  return (
    <div className="rounded-xl border border-line bg-panel-2/40 p-4">
      <div className="flex items-center gap-3">
        {brand ? <BrandTile brand={brand} size="md" /> : <span className="flex h-9 w-9 items-center justify-center rounded-lg bg-panel-3 text-[13px] font-semibold">{p.name[0]}</span>}
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-[12.5px] font-medium">{p.name}</span>
            {p.keySource === 'vault' && <Chip tone="ok"><KeyRound size={10} />Key saved</Chip>}
            {p.keySource === 'env' && <Chip tone="ok">From {p.envKeys.join(' / ')}</Chip>}
            {!p.hasKey && <Chip tone="warn">No key</Chip>}
            {p.capabilities.map((c) => <Chip key={c}>{CAPABILITY_LABEL[c]}</Chip>)}
          </div>
          {p.keyUrl && (
            <button onClick={() => copyText(p.keyUrl!, 'Link copied')} className="mt-0.5 truncate font-mono text-[11px] text-fg-subtle hover:text-fg-muted" title="Copy link">
              Get a key: {p.keyUrl}
            </button>
          )}
        </div>
      </div>
      <div className="mt-3 flex items-center gap-2">
        <div className="min-w-0 flex-1">
          <TextInput type="password" mono value={key} onChange={setKey} onEnter={() => { if (key.trim()) void save(); }}
            placeholder={p.hasKey ? 'Paste a new key to replace the saved one' : p.keyHint ?? 'API key'} ariaLabel={`${p.name} API key`} />
        </div>
        <Button variant="primary" onClick={() => void save()} disabled={busy || key.trim().length < 8}>Save</Button>
        <Button onClick={() => void test()} disabled={busy || (!p.hasKey && !key.trim())}>{busy ? <Loader2 size={13} className="animate-spin" /> : null}Test connection</Button>
        {p.keySource === 'vault' && <Button variant="ghost" onClick={() => void remove()} disabled={busy} title={`Remove the key from ${vault}`}><Trash2 size={13} /></Button>}
      </div>
      {result && <TestLine result={result} />}
    </div>
  );
}

function TestLine({ result }: { result: ProviderTestResult }) {
  return (
    <div className={cn('mt-2 flex items-start gap-1.5 text-[11.5px]', result.ok ? 'text-ok' : 'text-danger')}>
      {result.ok ? <Check size={13} className="mt-px shrink-0" /> : <CircleAlert size={13} className="mt-px shrink-0" />}
      <span className="min-w-0">{result.message} <span className="text-fg-subtle">· {result.latencyMs} ms</span></span>
    </div>
  );
}

const NONE = '__none__';

function CapabilityCard({ capability, providers, setting }: { capability: Capability; providers: ProviderStatus[]; setting: { provider: string | null; model: string | null } }) {
  const copy = CAP_COPY[capability];
  const [models, setModels] = useState<ModelInfo[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<ProviderTestResult | null>(null);
  const provider = providers.find((p) => p.id === setting.provider) ?? null;

  const load = (refresh = false) => {
    if (!setting.provider) { setModels(null); return; }
    const client = useStore.getState().client;
    if (!client) return;
    setBusy(true);
    client.call('providers.models', { provider: setting.provider, capability, refresh })
      .then((r) => setModels(r.models), (e: Error) => { setModels([]); toast(e.message, 'error'); })
      .finally(() => setBusy(false));
  };
  useEffect(() => { setResult(null); load(); }, [setting.provider]);

  const choose = (patch: { provider?: string | null; model?: string | null }) => call(setBusy, async (c) => {
    const next = { provider: patch.provider !== undefined ? patch.provider : setting.provider, model: patch.model !== undefined ? patch.model : patch.provider !== undefined ? null : setting.model };
    await c.call('providers.select', { capability, ...next });
    setResult(null);
  });
  const test = () => call(setBusy, async (c) => {
    if (!setting.provider || !setting.model) return;
    setResult(await c.call('providers.test', { provider: setting.provider, capability, model: setting.model }));
  });

  // The chosen model stays listed even when the catalog no longer has it (or has not loaded yet).
  const options = useMemo(() => {
    const list = (models ?? []).map((m) => ({ value: m.id, label: m.name, description: m.id, hint: price(m) }));
    return setting.model && !list.some((o) => o.value === setting.model) ? [{ value: setting.model, label: setting.model }, ...list] : list;
  }, [models, setting.model]);

  return (
    <section className="rounded-2xl border border-line bg-panel-2/30 p-5">
      <SectionTitle action={!setting.provider || !setting.model ? <Chip>Not set up</Chip> : provider?.hasKey ? <Chip tone="ok">Ready</Chip> : <Chip tone="warn">Needs a key</Chip>}>
        {copy.icon}{CAPABILITY_LABEL[capability]}
      </SectionTitle>
      <p className="-mt-1 mb-4 max-w-[640px] text-[11.5px] leading-relaxed text-fg-muted">{copy.blurb}</p>
      {!providers.length ? (
        <Notice>No provider offers this yet.</Notice>
      ) : (
        <div className="space-y-3">
          <div className="grid grid-cols-[200px_minmax(0,1fr)] gap-3">
            <Field label="Provider">
              <Dropdown variant="field" placement="auto" menuWidth="trigger" value={setting.provider ?? NONE} title={`${CAPABILITY_LABEL[capability]} provider`}
                options={[{ value: NONE, label: 'Not set' }, ...providers.map((p) => ({ value: p.id, label: p.name, ...(p.hasKey ? {} : { note: 'No key' }) }))]}
                onChange={(v) => void choose({ provider: v === NONE ? null : v })} />
            </Field>
            <Field label="Model" hint={models ? `${models.length} models — type to search` : undefined}>
              <div className="flex items-center gap-2">
                <Combobox value={setting.model} options={options} loading={busy && !models} disabled={!setting.provider}
                  ariaLabel={`${CAPABILITY_LABEL[capability]} model`} placeholder={setting.provider ? 'Search models' : 'Choose a provider first'}
                  emptyText={models?.length ? 'No model matches' : 'No models'} onChange={(v) => void choose({ model: v })} />
                <button onClick={() => load(true)} disabled={!setting.provider || busy} title="Reload the model list"
                  className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-fg-subtle hover:bg-panel-3 hover:text-fg disabled:opacity-40">
                  <RefreshCw size={13} className={busy ? 'animate-spin' : undefined} />
                </button>
              </div>
            </Field>
          </div>
          <div className="flex items-center gap-2">
            <Button onClick={() => void test()} disabled={busy || !setting.provider || !setting.model}>Test</Button>
            {provider && !provider.hasKey && <span className="text-[11.5px] text-warn">Add the {provider.name} key above first.</span>}
          </div>
          {result && <TestLine result={result} />}
        </div>
      )}
    </section>
  );
}

/** "$3.00/M in" from the per-token input price, else a per-image price, from the provider's USD strings. */
function price(m: ModelInfo): string | undefined {
  const p = m.pricing;
  if (!p) return undefined;
  const prompt = Number(p.prompt);
  if (prompt > 0) return `$${(prompt * 1e6).toFixed(2)}/M in`;
  const image = Number(p.image);
  if (image > 0) return `$${image.toFixed(3)}/image`;
  if (p.prompt === '0' && p.completion === '0') return 'free';
  return undefined;
}
