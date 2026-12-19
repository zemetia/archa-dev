import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  createOpenRouter, decisionFromLlm, imageSize, MemoryVault, parseDecision, ProviderError, ProviderRegistry, ProviderStore, redact,
  type CallContext, type ProviderModule,
} from '../src';

/* Model API layer (blueprint AI_PROVIDERS): registries, the store, the OpenRouter adapter — fetch is always mocked. */

const PNG_1x1 = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
const KEY = 'sk-or-v1-abcdef0123456789';

type Call = { url: string; method: string; headers: Record<string, string>; body: unknown };
/** A fetch that answers by URL suffix and records every request. */
function mockFetch(routes: Record<string, (call: Call) => { status?: number; json?: unknown; text?: string }>) {
  const calls: Call[] = [];
  const fn = (async (input: string | URL | Request, init?: RequestInit) => {
    const url = String(input);
    const call: Call = { url, method: init?.method ?? 'GET', headers: (init?.headers ?? {}) as Record<string, string>, body: init?.body ? JSON.parse(String(init.body)) : undefined };
    calls.push(call);
    const route = Object.keys(routes).find((k) => url.endsWith(k));
    if (!route) return new Response('not found', { status: 404 });
    const r = routes[route]!(call);
    return new Response(r.text ?? JSON.stringify(r.json ?? {}), { status: r.status ?? 200, headers: { 'content-type': 'application/json' } });
  }) as typeof fetch;
  return { fn, calls };
}

const ctx = (fetchFn: typeof fetch, signal = AbortSignal.timeout(5000)): CallContext => ({ apiKey: KEY, fetch: fetchFn, signal });

const CATALOG = {
  data: [
    { id: 'anthropic/claude-sonnet-4.5', name: 'Claude Sonnet 4.5', context_length: 200000, pricing: { prompt: '0.000003', completion: '0.000015' }, architecture: { input_modalities: ['text', 'image'], output_modalities: ['text'] } },
    { id: 'google/gemini-2.5-flash-image', name: 'Gemini 2.5 Flash Image', architecture: { input_modalities: ['text', 'image'], output_modalities: ['image', 'text'] } },
    { id: 'black-forest-labs/flux', name: 'FLUX', architecture: { output_modalities: ['image'] } },
    { id: 'old/model', name: 'Old', architecture: { modality: 'text->text' } },
    { id: 'openrouter/auto', name: 'Auto Router', architecture: { output_modalities: ['text', 'image'] } },
  ],
};

let home: string;
beforeEach(() => { home = mkdtempSync(join(tmpdir(), 'archa-providers-')); process.env.ARCHA_HOME = home; });
afterEach(() => { delete process.env.ARCHA_HOME; rmSync(home, { recursive: true, force: true }); });

describe('ProviderRegistry', () => {
  const fake = (id: string, caps: Partial<Pick<ProviderModule, 'llm' | 'image' | 'decision'>>): ProviderModule => ({ id, name: id, envKeys: [], verifyKey: async () => 'ok', ...caps });
  const llm = { listModels: async () => [], complete: async () => ({ text: 'hi', model: 'm' }) };

  it('files each adapter under its own capability', () => {
    const r = new ProviderRegistry([createOpenRouter(), fake('other', { llm })]);
    expect(r.llm.providers()).toEqual(['openrouter', 'other']);
    expect(r.image.providers()).toEqual(['openrouter']);
    expect(r.decision.providers()).toEqual(['openrouter']);
    expect(r.adapter('image', 'other')).toBeUndefined();
  });

  it('refuses a duplicate id and a module with no capability', () => {
    expect(() => new ProviderRegistry([fake('a', { llm }), fake('a', { llm })])).toThrow(/twice/);
    expect(() => new ProviderRegistry([fake('b', {})])).toThrow(/no capability/);
  });
});

describe('OpenRouter adapter', () => {
  it('splits the catalog by output modality', async () => {
    const { fn } = mockFetch({ '/models': () => ({ json: CATALOG }) });
    const or = createOpenRouter();
    expect((await or.llm!.listModels(ctx(fn))).map((m) => m.id)).toEqual(['anthropic/claude-sonnet-4.5', 'google/gemini-2.5-flash-image', 'old/model', 'openrouter/auto']);
    expect((await or.image!.listModels(ctx(fn))).map((m) => m.id)).toEqual(['google/gemini-2.5-flash-image', 'black-forest-labs/flux']);
  });

  it('sends a chat completion with the key as a bearer token', async () => {
    const { fn, calls } = mockFetch({ '/chat/completions': () => ({ json: { model: 'anthropic/claude-sonnet-4.5', choices: [{ message: { content: 'Hello' } }], usage: { prompt_tokens: 3, completion_tokens: 1 } } }) });
    const r = await createOpenRouter().llm!.complete({ model: 'anthropic/claude-sonnet-4.5', messages: [{ role: 'user', content: 'Hi' }], maxTokens: 5 }, ctx(fn));
    expect(r).toEqual({ text: 'Hello', model: 'anthropic/claude-sonnet-4.5', usage: { inputTokens: 3, outputTokens: 1 } });
    expect(calls[0]!.headers.Authorization).toBe(`Bearer ${KEY}`);
    expect(calls[0]!.body).toMatchObject({ model: 'anthropic/claude-sonnet-4.5', max_tokens: 5, messages: [{ role: 'user', content: 'Hi' }] });
  });

  it('generates an image: modalities, aspect ratio, reference pictures, data URL back', async () => {
    const { fn, calls } = mockFetch({
      '/models': () => ({ json: CATALOG }),
      '/chat/completions': () => ({ json: { choices: [{ message: { content: 'Here you go', images: [{ type: 'image_url', image_url: { url: `data:image/png;base64,${PNG_1x1}` } }] } }] } }),
    });
    const or = createOpenRouter();
    const r = await or.image!.generate({ model: 'google/gemini-2.5-flash-image', prompt: 'a red fox', aspectRatio: '16:9', inputImages: [`data:image/png;base64,${PNG_1x1}`] }, ctx(fn));
    expect(r.images).toEqual([{ dataUrl: `data:image/png;base64,${PNG_1x1}`, mime: 'image/png' }]);
    expect(r.text).toBe('Here you go');
    const body = calls[0]!.body as { modalities: string[]; image_config: unknown; messages: Array<{ content: unknown }> };
    expect(body.modalities).toEqual(['image', 'text']);
    expect(body.image_config).toEqual({ aspect_ratio: '16:9' });
    expect(body.messages[0]!.content).toEqual([{ type: 'text', text: 'a red fox' }, { type: 'image_url', image_url: { url: `data:image/png;base64,${PNG_1x1}` } }]);
    // An image-only model (seen in the catalog) is asked for images only.
    await or.image!.listModels(ctx(fn));
    await or.image!.generate({ model: 'black-forest-labs/flux', prompt: 'x' }, ctx(fn));
    expect((calls.at(-1)!.body as { modalities: string[] }).modalities).toEqual(['image']);
  });

  it('says so when a model returns no picture', async () => {
    const { fn } = mockFetch({ '/chat/completions': () => ({ json: { choices: [{ message: { content: 'I cannot draw' } }] } }) });
    await expect(createOpenRouter().image!.generate({ model: 'anthropic/claude-sonnet-4.5', prompt: 'x' }, ctx(fn))).rejects.toMatchObject({ code: 'PROVIDER_BAD_RESPONSE', message: expect.stringContaining('I cannot draw') });
  });

  it('maps HTTP failures to error kinds and never leaks the key', async () => {
    const { fn } = mockFetch({
      '/key': () => ({ status: 401, json: { error: { message: `Invalid key ${KEY}` } } }),
      '/chat/completions': () => ({ status: 402, json: { error: { message: 'Insufficient credits' } } }),
    });
    const or = createOpenRouter();
    const auth = await or.verifyKey(ctx(fn)).catch((e: ProviderError) => e);
    expect(auth).toBeInstanceOf(ProviderError);
    expect((auth as ProviderError).code).toBe('PROVIDER_AUTH');
    expect((auth as ProviderError).message).not.toContain(KEY);
    await expect(or.llm!.complete({ model: 'm', messages: [{ role: 'user', content: 'x' }] }, ctx(fn))).rejects.toMatchObject({ code: 'PROVIDER_CREDITS' });
  });

  it('turns a 200 with an error object into a provider error', async () => {
    const { fn } = mockFetch({ '/chat/completions': () => ({ json: { error: { message: 'Upstream failed' } } }) });
    await expect(createOpenRouter().llm!.complete({ model: 'm', messages: [{ role: 'user', content: 'x' }] }, ctx(fn))).rejects.toMatchObject({ code: 'PROVIDER_PROVIDER', message: expect.stringContaining('Upstream failed') });
  });

  it('times out with PROVIDER_TIMEOUT', async () => {
    const hang = ((_: unknown, init?: RequestInit) => new Promise((_, reject) => {
      init?.signal?.addEventListener('abort', () => reject(init.signal!.reason));
    })) as typeof fetch;
    await expect(createOpenRouter().verifyKey(ctx(hang, AbortSignal.timeout(20)))).rejects.toMatchObject({ code: 'PROVIDER_TIMEOUT' });
  });

  it('reports key usage from /key', async () => {
    const { fn } = mockFetch({ '/key': () => ({ json: { data: { label: 'archa', usage: 1.5, limit: null } } }) });
    expect(await createOpenRouter().verifyKey(ctx(fn))).toBe('Key "archa" works · $1.50 used · no limit');
  });
});

describe('Decision AI on an LLM', () => {
  const req = { model: 'm', question: 'Which agent?', options: [{ id: 'claude' }, { id: 'agy' }] };

  it('reads a JSON decision and checks the choice', () => {
    expect(parseDecision('{"choice":"AGY","reason":"faster","confidence":0.8}', req)).toEqual({ choice: 'agy', reason: 'faster', confidence: 0.8 });
    expect(parseDecision('I would pick claude here.', req).choice).toBe('claude');
    expect(() => parseDecision('{"choice":"codex"}', req)).toThrow(/did not pick/);
  });

  it('asks the LLM with temperature 0', async () => {
    let seen: unknown;
    const d = decisionFromLlm({ listModels: async () => [], complete: async (r) => { seen = r; return { text: '{"choice":"claude","reason":"r"}', model: 'm' }; } });
    expect(await d.decide(req, ctx(fetch))).toEqual({ choice: 'claude', reason: 'r' });
    expect(seen).toMatchObject({ temperature: 0, model: 'm' });
  });
});

describe('ProviderStore', () => {
  const store = (fetchFn: typeof fetch, opts: { env?: Record<string, string>; vault?: MemoryVault } = {}) =>
    new ProviderStore({ registry: new ProviderRegistry([createOpenRouter()]), vault: opts.vault ?? new MemoryVault(), fetch: fetchFn, env: opts.env ?? {}, file: join(home, 'providers.json') });

  it('keeps keys in the vault and settings without secrets in providers.json', async () => {
    const vault = new MemoryVault();
    const s = store(fetch, { vault });
    expect((await s.overview()).providers[0]).toMatchObject({ id: 'openrouter', hasKey: false, keySource: null, capabilities: ['llm', 'image', 'decision'] });
    await s.setKey({ provider: 'openrouter', key: KEY });
    expect(await vault.get('provider:openrouter')).toBe(KEY);
    const o = await s.select({ capability: 'image', provider: 'openrouter', model: null });
    expect(o.providers[0]).toMatchObject({ hasKey: true, keySource: 'vault' });
    expect(o.settings.image).toEqual({ provider: 'openrouter', model: 'google/gemini-2.5-flash-image' });
    expect(readFileSync(join(home, 'providers.json'), 'utf8')).not.toContain(KEY);
    await s.setKey({ provider: 'openrouter', key: null });
    expect((await s.overview()).providers[0]!.hasKey).toBe(false);
  });

  it('falls back to OPENROUTER_API_KEY', async () => {
    const s = store(fetch, { env: { OPENROUTER_API_KEY: KEY } });
    expect((await s.overview()).providers[0]).toMatchObject({ hasKey: true, keySource: 'env' });
  });

  it('says what to set up before a call', async () => {
    const s = store(fetch);
    await expect(s.complete({ messages: [{ role: 'user', content: 'x' }] })).rejects.toMatchObject({ code: 'PROVIDER_NOT_CONFIGURED' });
    await s.select({ capability: 'llm', provider: 'openrouter', model: 'anthropic/claude-sonnet-4.5' });
    await expect(s.complete({ messages: [{ role: 'user', content: 'x' }] })).rejects.toMatchObject({ code: 'PROVIDER_NO_KEY' });
    await expect(s.select({ capability: 'llm', provider: 'nope', model: null })).rejects.toThrow(/Unknown provider/);
  });

  it('routes each capability to its chosen model', async () => {
    const { fn, calls } = mockFetch({
      '/chat/completions': (c) => {
        const b = c.body as { model: string; modalities?: string[] };
        if (b.modalities) return { json: { choices: [{ message: { images: [{ image_url: { url: `data:image/png;base64,${PNG_1x1}` } }] } }] } };
        return { json: { choices: [{ message: { content: b.model === 'google/gemini-2.5-flash' ? '{"choice":"b","reason":"r"}' : 'text' } }] } };
      },
    });
    const s = store(fn, { env: { OPENROUTER_API_KEY: KEY } });
    await s.select({ capability: 'llm', provider: 'openrouter', model: 'anthropic/claude-sonnet-4.5' });
    await s.select({ capability: 'image', provider: 'openrouter', model: null });
    await s.select({ capability: 'decision', provider: 'openrouter', model: null });
    expect(await s.complete({ messages: [{ role: 'user', content: 'x' }] })).toMatchObject({ text: 'text', provider: 'openrouter', model: 'anthropic/claude-sonnet-4.5' });
    expect(await s.decide({ question: 'q', options: [{ id: 'a' }, { id: 'b' }] })).toMatchObject({ choice: 'b', model: 'google/gemini-2.5-flash' });
    const img = await s.generateImage({ prompt: 'fox' });
    expect(img).toMatchObject({ provider: 'openrouter', model: 'google/gemini-2.5-flash-image' });
    expect(calls.map((c) => (c.body as { model: string }).model)).toEqual(['anthropic/claude-sonnet-4.5', 'google/gemini-2.5-flash', 'google/gemini-2.5-flash-image']);
  });

  it('tests a key and a model without a paid call, and caches the catalog', async () => {
    const { fn, calls } = mockFetch({ '/key': () => ({ json: { data: { label: 'k' } } }), '/models': () => ({ json: CATALOG }) });
    const s = store(fn);
    expect(await s.test({ provider: 'openrouter' })).toMatchObject({ ok: false, message: expect.stringContaining('No OpenRouter key') });
    expect(await s.test({ provider: 'openrouter', key: KEY, capability: 'image', model: 'black-forest-labs/flux' })).toMatchObject({ ok: true, models: 2 });
    expect(await s.test({ provider: 'openrouter', key: KEY, capability: 'image', model: 'anthropic/claude-sonnet-4.5' })).toMatchObject({ ok: false });
    expect(calls.filter((c) => c.url.endsWith('/models'))).toHaveLength(1);
    expect(calls.some((c) => c.url.endsWith('/chat/completions'))).toBe(false);
    expect((await s.models({ provider: 'openrouter', capability: 'llm' })).cached).toBe(false);
    expect((await s.models({ provider: 'openrouter', capability: 'llm' })).cached).toBe(true);
  });
});

describe('helpers', () => {
  it('reads picture sizes from headers', () => {
    expect(imageSize(Buffer.from(PNG_1x1, 'base64'))).toEqual({ width: 1, height: 1 });
    expect(imageSize(Buffer.from('nope'))).toBeNull();
  });

  it('redacts keys and bearer tokens', () => {
    expect(redact(`bad ${KEY} and Bearer abc.def`, KEY)).toBe('bad *** and Bearer ***');
  });
});
