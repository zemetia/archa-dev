import { z } from 'zod';
import {
  CAPABILITY_LABEL, decideParams, llmCompleteParams, providerParams,
  type Capability, type CapabilitySetting, type DecideResult, type KeySource, type LlmCompleteResult, type ModelInfo, type ProviderTestResult, type ProvidersOverview,
} from '@archa/protocol';
import { paths, readJson, writeJsonAtomic } from '@archa/protocol/node';
import { parse } from '../accounts';
import { builtinProviders } from './builtin';
import { referenceDataUrl } from './images';
import { ProviderRegistry } from './registry';
import { ProviderError, capabilitiesOf, type CallContext, type ImageResponse } from './types';
import { KeychainVault, type SecretVault } from './vault';

/*
 * Model API settings and calls (blueprint AI_PROVIDERS/02): which provider + model serves each
 * capability (ARCHA_HOME/providers.json, no secrets), keys in the SecretVault (OS keychain) with an
 * env-variable fallback, the per-provider model catalog cache, and the one place that gives adapters
 * a key and a timeout. The host's RPC handlers and the generate_image tool call only this.
 */

const slot = z.object({ provider: z.string().nullable(), model: z.string().nullable() });
const fileSchema = z.object({ version: z.literal(1), settings: z.object({ llm: slot, image: slot, decision: slot }) });
type StoreFile = z.infer<typeof fileSchema>;
const EMPTY_SLOT: CapabilitySetting = { provider: null, model: null };
const EMPTY: StoreFile = { version: 1, settings: { llm: EMPTY_SLOT, image: EMPTY_SLOT, decision: EMPTY_SLOT } };

export const PROVIDER_TIMEOUTS = { verify: 15_000, models: 20_000, llm: 120_000, image: 180_000, decision: 30_000 };
const MODELS_TTL = 10 * 60_000;
const vaultName = (provider: string) => `provider:${provider}`;

export type ProviderStoreOptions = {
  registry?: ProviderRegistry;
  vault?: SecretVault;
  /** providers.json; default ARCHA_HOME/providers.json. */
  file?: string;
  fetch?: typeof fetch;
  env?: Record<string, string | undefined>;
  changed?: () => void;
  timeouts?: Partial<typeof PROVIDER_TIMEOUTS>;
};

export type ImageGenerateInput = { prompt: string; model?: string; aspectRatio?: string; reference?: string[] };

export class ProviderStore {
  readonly registry: ProviderRegistry;
  private vault: SecretVault;
  private file: string;
  private fetchFn: typeof fetch;
  private env: Record<string, string | undefined>;
  private changed: () => void;
  private timeouts: typeof PROVIDER_TIMEOUTS;
  /** Vault reads cost a PowerShell start on Windows; a key is read once and cached (null = none stored). */
  private keys = new Map<string, Promise<string | null>>();
  private catalog = new Map<string, { at: number; models: ModelInfo[] }>();

  constructor(opts: ProviderStoreOptions = {}) {
    this.registry = opts.registry ?? new ProviderRegistry(builtinProviders());
    this.vault = opts.vault ?? new KeychainVault();
    this.file = opts.file ?? paths.providers();
    this.fetchFn = opts.fetch ?? ((...a) => fetch(...a));
    this.env = opts.env ?? process.env;
    this.changed = opts.changed ?? (() => {});
    this.timeouts = { ...PROVIDER_TIMEOUTS, ...opts.timeouts };
  }

  /* ------------------------------- settings ------------------------------- */

  async overview(): Promise<ProvidersOverview> {
    const providers = await Promise.all(this.registry.list().map(async (m) => {
      const { source } = await this.key(m.id).catch(() => ({ source: null as KeySource }));
      return { id: m.id, name: m.name, capabilities: capabilitiesOf(m), keyUrl: m.keyUrl, keyHint: m.keyHint, envKeys: m.envKeys, hasKey: source !== null, keySource: source };
    }));
    return { providers, settings: this.load().settings, vault: this.vault.name };
  }

  async setKey(params: unknown): Promise<ProvidersOverview> {
    const p = parse(providerParams.setKey, params);
    this.module(p.provider);
    if (p.key === null) await this.vault.delete(vaultName(p.provider));
    else await this.vault.set(vaultName(p.provider), p.key);
    this.keys.set(p.provider, Promise.resolve(p.key));
    this.changed();
    return this.overview();
  }

  async select(params: unknown): Promise<ProvidersOverview> {
    const p = parse(providerParams.select, params);
    const st = this.load();
    if (p.provider === null) st.settings[p.capability] = { ...EMPTY_SLOT };
    else {
      const adapter = this.registry.adapter(p.capability, this.module(p.provider).id);
      if (!adapter) throw new ProviderError('UNSUPPORTED', `${this.module(p.provider).name} has no ${CAPABILITY_LABEL[p.capability]}`);
      st.settings[p.capability] = { provider: p.provider, model: p.model ?? adapter.defaultModel ?? null };
    }
    writeJsonAtomic(this.file, st, { mode: 0o600 });
    this.changed();
    return this.overview();
  }

  async models(params: unknown): Promise<{ models: ModelInfo[]; cached: boolean }> {
    const p = parse(providerParams.models, params);
    const adapter = this.registry.adapter(p.capability, this.module(p.provider).id);
    if (!adapter) throw new ProviderError('UNSUPPORTED', `${this.module(p.provider).name} has no ${CAPABILITY_LABEL[p.capability]}`);
    const cacheKey = `${p.provider}:${p.capability}`;
    const hit = this.catalog.get(cacheKey);
    if (hit && !p.refresh && Date.now() - hit.at < MODELS_TTL) return { models: hit.models, cached: true };
    // Catalogs are often public; a stored key is sent when there is one.
    const { key } = await this.key(p.provider).catch(() => ({ key: null }));
    const models = await adapter.listModels(this.context(key ?? '', this.timeouts.models));
    models.sort((a, b) => a.name.localeCompare(b.name));
    this.catalog.set(cacheKey, { at: Date.now(), models });
    return { models, cached: false };
  }

  async test(params: unknown): Promise<ProviderTestResult> {
    const p = parse(providerParams.test, params);
    const mod = this.module(p.provider);
    const started = Date.now();
    const done = (ok: boolean, message: string, models?: number): ProviderTestResult => ({ ok, message, latencyMs: Date.now() - started, ...(models !== undefined ? { models } : {}) });
    const key = p.key || (await this.key(p.provider).catch(() => ({ key: null }))).key;
    if (!key) return done(false, `No ${mod.name} key yet — paste one first.`);
    try {
      let message = await mod.verifyKey(this.context(key, this.timeouts.verify));
      if (p.capability && p.model) {
        const { models } = await this.models({ provider: p.provider, capability: p.capability });
        if (!models.some((m) => m.id === p.model)) return done(false, `${message}, but ${p.model} is not a ${CAPABILITY_LABEL[p.capability]} model on ${mod.name}.`, models.length);
        message += ` · ${p.model} is available`;
        return done(true, message, models.length);
      }
      return done(true, message);
    } catch (e) {
      return done(false, (e as Error).message);
    }
  }

  /* --------------------------------- calls --------------------------------- */

  async complete(params: unknown, signal?: AbortSignal): Promise<LlmCompleteResult> {
    const p = parse(llmCompleteParams, params);
    const { provider, model, key } = await this.resolve('llm', p.model);
    const r = await this.registry.llm.get(provider)!.complete({ model, messages: p.messages, temperature: p.temperature, maxTokens: p.maxTokens }, this.context(key, this.timeouts.llm, signal));
    return { text: r.text, provider, model: r.model, ...(r.usage ? { usage: r.usage } : {}) };
  }

  async decide(params: unknown, signal?: AbortSignal): Promise<DecideResult> {
    const p = parse(decideParams, params);
    const { provider, model, key } = await this.resolve('decision', p.model);
    const r = await this.registry.decision.get(provider)!.decide({ model, question: p.question, options: p.options, context: p.context }, this.context(key, this.timeouts.decision, signal));
    return { ...r, provider, model };
  }

  async generateImage(input: ImageGenerateInput, signal?: AbortSignal): Promise<ImageResponse & { provider: string }> {
    const { provider, model, key } = await this.resolve('image', input.model);
    const inputImages = input.reference?.length ? await Promise.all(input.reference.map(referenceDataUrl)) : undefined;
    const r = await this.registry.image.get(provider)!.generate({ model, prompt: input.prompt, aspectRatio: input.aspectRatio, inputImages }, this.context(key, this.timeouts.image, signal));
    return { ...r, provider };
  }

  /* -------------------------------- internals -------------------------------- */

  private load(): StoreFile {
    const st = readJson(this.file, fileSchema, EMPTY);
    return { version: 1, settings: { ...EMPTY.settings, ...st.settings } };
  }

  private module(id: string) {
    const m = this.registry.get(id);
    if (!m) throw new ProviderError('UNSUPPORTED', `Unknown provider "${id}" (known: ${this.registry.list().map((x) => x.id).join(', ')})`);
    return m;
  }

  private async key(provider: string): Promise<{ key: string | null; source: KeySource }> {
    if (!this.keys.has(provider)) {
      const read = this.vault.get(vaultName(provider));
      this.keys.set(provider, read);
      read.catch(() => this.keys.delete(provider));
    }
    const stored = await this.keys.get(provider)!;
    if (stored) return { key: stored, source: 'vault' };
    for (const name of this.module(provider).envKeys) {
      const v = this.env[name]?.trim();
      if (v) return { key: v, source: 'env' };
    }
    return { key: null, source: null };
  }

  /** The provider, model and key for a capability, or an error that says what to set up. */
  private async resolve(capability: Capability, modelOverride?: string): Promise<{ provider: string; model: string; key: string }> {
    const label = CAPABILITY_LABEL[capability];
    const s = this.load().settings[capability];
    if (!s.provider) throw new ProviderError('NOT_CONFIGURED', `No ${label} is set up — open Settings → Model APIs and choose a provider and model.`);
    const mod = this.module(s.provider);
    const adapter = this.registry.adapter(capability, mod.id);
    if (!adapter) throw new ProviderError('UNSUPPORTED', `${mod.name} has no ${label}`);
    const model = modelOverride ?? s.model ?? adapter.defaultModel;
    if (!model) throw new ProviderError('NOT_CONFIGURED', `No ${label} model chosen — pick one in Settings → Model APIs.`);
    const { key } = await this.key(mod.id);
    if (!key) throw new ProviderError('NO_KEY', `No ${mod.name} API key — add it in Settings → Model APIs${mod.envKeys.length ? ` or set ${mod.envKeys.join(' / ')}` : ''}.`);
    return { provider: mod.id, model, key };
  }

  private context(apiKey: string, timeoutMs: number, signal?: AbortSignal): CallContext {
    const timeout = AbortSignal.timeout(timeoutMs);
    return { apiKey, fetch: this.fetchFn, signal: signal ? AbortSignal.any([timeout, signal]) : timeout };
  }
}
