import type { ModelInfo } from '@archa/protocol';
import { decisionFromLlm } from './decision';
import { requestJson } from './http';
import { ProviderError, type CallContext, type GeneratedImage, type ImageAdapter, type LlmAdapter, type ProviderModule } from './types';

/*
 * OpenRouter (blueprint AI_PROVIDERS/03): one key, hundreds of models behind an OpenAI-style API.
 * LLM = /chat/completions; image generation = /chat/completions with `modalities` including "image"
 * (pictures come back as data: URLs in message.images); key check = GET /key (spends nothing).
 * The model catalog (/models) is split per capability by output modality: text out → LLM, image out → Image
 * (models that do both, like Gemini Flash Image, are in both lists).
 */

export const OPENROUTER_BASE = 'https://openrouter.ai/api/v1';

type OrModel = {
  id: string; name?: string; description?: string; context_length?: number;
  pricing?: { prompt?: string; completion?: string; image?: string };
  architecture?: { input_modalities?: string[]; output_modalities?: string[]; modality?: string };
};
type OrMessage = { content?: string | Array<{ type?: string; text?: string }> | null; images?: Array<{ type?: string; image_url?: { url?: string } }> };
type OrChat = { model?: string; choices?: Array<{ message?: OrMessage; finish_reason?: string }>; usage?: { prompt_tokens?: number; completion_tokens?: number }; error?: { message?: string } };

const outputs = (m: OrModel): string[] => m.architecture?.output_modalities ?? (m.architecture?.modality?.split('->')[1]?.split('+') ?? ['text']);
const toInfo = (m: OrModel): ModelInfo => ({
  id: m.id, name: m.name ?? m.id,
  ...(m.description ? { description: m.description.slice(0, 400) } : {}),
  ...(m.context_length ? { contextLength: m.context_length } : {}),
  ...(m.pricing ? { pricing: { prompt: m.pricing.prompt, completion: m.pricing.completion, image: m.pricing.image } } : {}),
});

const text = (msg: OrMessage | undefined): string =>
  typeof msg?.content === 'string' ? msg.content : (msg?.content ?? []).map((p) => p.text ?? '').join('');

export function createOpenRouter(opts: { baseUrl?: string } = {}): ProviderModule {
  const base = (opts.baseUrl ?? OPENROUTER_BASE).replace(/\/+$/, '');
  const headers = (ctx: CallContext) => ({ Authorization: `Bearer ${ctx.apiKey}`, 'X-Title': 'ArchaDev' });
  /** Output modalities seen in the catalog, so image-only models get modalities: ["image"]. */
  const modalities = new Map<string, string[]>();

  async function catalog(ctx: CallContext): Promise<OrModel[]> {
    const r = await requestJson<{ data?: OrModel[] }>(`${base}/models`, { headers: headers(ctx) }, ctx, 'OpenRouter models');
    if (!Array.isArray(r.data)) throw new ProviderError('BAD_RESPONSE', 'OpenRouter models: no data list');
    for (const m of r.data) modalities.set(m.id, outputs(m));
    return r.data;
  }

  async function chat(body: Record<string, unknown>, ctx: CallContext, label: string): Promise<OrChat> {
    const r = await requestJson<OrChat>(`${base}/chat/completions`, { headers: headers(ctx), body }, ctx, label);
    // OpenRouter can answer 200 with an error object (an upstream provider failed mid-request).
    if (r.error?.message) throw new ProviderError('PROVIDER', `${label}: ${r.error.message}`);
    return r;
  }

  const llm: LlmAdapter = {
    defaultModel: 'anthropic/claude-sonnet-4.5',
    async listModels(ctx) {
      return (await catalog(ctx)).filter((m) => outputs(m).includes('text')).map(toInfo);
    },
    async complete(req, ctx) {
      const r = await chat({
        model: req.model, messages: req.messages,
        ...(req.temperature !== undefined ? { temperature: req.temperature } : {}),
        ...(req.maxTokens !== undefined ? { max_tokens: req.maxTokens } : {}),
      }, ctx, 'OpenRouter chat');
      const choice = r.choices?.[0];
      if (!choice?.message) throw new ProviderError('BAD_RESPONSE', 'OpenRouter chat: no choices in the reply');
      return {
        text: text(choice.message), model: r.model ?? req.model,
        ...(r.usage ? { usage: { inputTokens: r.usage.prompt_tokens, outputTokens: r.usage.completion_tokens } } : {}),
      };
    },
  };

  const image: ImageAdapter = {
    defaultModel: 'google/gemini-2.5-flash-image',
    async listModels(ctx) {
      // OpenRouter's own routers (openrouter/auto…) list image output but do not promise a picture.
      return (await catalog(ctx)).filter((m) => outputs(m).includes('image') && !m.id.startsWith('openrouter/')).map(toInfo);
    },
    async generate(req, ctx) {
      const known = modalities.get(req.model);
      const content = req.inputImages?.length
        ? [{ type: 'text', text: req.prompt }, ...req.inputImages.map((url) => ({ type: 'image_url', image_url: { url } }))]
        : req.prompt;
      const r = await chat({
        model: req.model,
        messages: [{ role: 'user', content }],
        modalities: known && !known.includes('text') ? ['image'] : ['image', 'text'],
        ...(req.aspectRatio ? { image_config: { aspect_ratio: req.aspectRatio } } : {}),
      }, ctx, 'OpenRouter image');
      const msg = r.choices?.[0]?.message;
      const images: GeneratedImage[] = [];
      for (const im of msg?.images ?? []) {
        const url = im.image_url?.url;
        if (!url) continue;
        images.push(url.startsWith('data:') ? fromDataUrl(url) : await download(url, ctx));
      }
      const said = text(msg).trim();
      if (!images.length) throw new ProviderError('BAD_RESPONSE', `OpenRouter image: ${req.model} returned no picture${said ? ` — it said: ${said.slice(0, 300)}` : ''}. Pick an image model in Settings → Model APIs.`);
      return { images, model: r.model ?? req.model, ...(said ? { text: said } : {}) };
    },
  };

  return {
    id: 'openrouter',
    name: 'OpenRouter',
    keyUrl: 'https://openrouter.ai/settings/keys',
    keyHint: 'sk-or-v1-…',
    envKeys: ['OPENROUTER_API_KEY'],
    async verifyKey(ctx) {
      const r = await requestJson<{ data?: { label?: string; usage?: number; limit?: number | null; limit_remaining?: number | null; is_free_tier?: boolean } }>(
        `${base}/key`, { headers: headers(ctx) }, ctx, 'OpenRouter key');
      const d = r.data ?? {};
      const left = typeof d.limit_remaining === 'number' ? ` · $${d.limit_remaining.toFixed(2)} left` : d.limit === null ? ' · no limit' : '';
      return `Key ${d.label ? `"${d.label}" ` : ''}works${d.is_free_tier ? ' (free tier)' : ''}${typeof d.usage === 'number' ? ` · $${d.usage.toFixed(2)} used` : ''}${left}`;
    },
    llm,
    image,
    decision: decisionFromLlm(llm, 'google/gemini-2.5-flash'),
  };
}

function fromDataUrl(url: string): GeneratedImage {
  const mime = /^data:([^;,]+)/.exec(url)?.[1] ?? 'image/png';
  return { dataUrl: url, mime };
}

/** Some upstreams answer with a short-lived https URL instead of inline data. */
async function download(url: string, ctx: CallContext): Promise<GeneratedImage> {
  if (!/^https:\/\//.test(url)) throw new ProviderError('BAD_RESPONSE', 'OpenRouter image: unsupported picture URL');
  let res: Response;
  try {
    res = await ctx.fetch(url, { signal: ctx.signal });
  } catch (e) {
    throw new ProviderError(ctx.signal.aborted ? 'TIMEOUT' : 'NETWORK', `OpenRouter image download: ${(e as Error).message}`);
  }
  if (!res.ok) throw new ProviderError('PROVIDER', `OpenRouter image download: ${res.status}`);
  const mime = res.headers.get('content-type')?.split(';')[0] ?? 'image/png';
  const buf = Buffer.from(await res.arrayBuffer());
  return { dataUrl: `data:${mime};base64,${buf.toString('base64')}`, mime };
}
