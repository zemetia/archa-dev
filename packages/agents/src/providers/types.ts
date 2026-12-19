import type { Capability, ModelInfo, ProviderInfo } from '@archa/protocol';

/*
 * Capability interfaces of the Model API layer (blueprint AI_PROVIDERS/01). A provider module (one
 * file per aggregator) implements the key check plus any of the three capability adapters; the
 * registry files them under each capability. Adapters never read keys, files or settings themselves:
 * the ProviderStore hands them a CallContext per call.
 */

/** What every adapter call gets: the key, an abort signal (timeout + caller cancel) and fetch (mocked in tests). */
export type CallContext = {
  apiKey: string;
  signal: AbortSignal;
  fetch: typeof fetch;
};

export type ChatMessage = { role: 'system' | 'user' | 'assistant'; content: string };

/* ---------------------------------- (1) LLM --------------------------------- */

export type LlmRequest = { model: string; messages: ChatMessage[]; temperature?: number; maxTokens?: number };
export type LlmResponse = { text: string; model: string; usage?: { inputTokens?: number; outputTokens?: number } };

export interface LlmAdapter {
  /** Suggested model when the person picks this provider without a model. */
  defaultModel?: string;
  listModels(ctx: CallContext): Promise<ModelInfo[]>;
  complete(req: LlmRequest, ctx: CallContext): Promise<LlmResponse>;
}

/* ----------------------------- (2) Image generator ----------------------------- */

export type ImageRequest = {
  model: string;
  prompt: string;
  /** "16:9" etc.; adapters that cannot honour it ignore it. */
  aspectRatio?: string;
  /** Pictures to edit or follow, as data: URLs. */
  inputImages?: string[];
};
export type GeneratedImage = { dataUrl: string; mime: string };
export type ImageResponse = { images: GeneratedImage[]; model: string; /** Any text the model sent along. */ text?: string };

export interface ImageAdapter {
  defaultModel?: string;
  listModels(ctx: CallContext): Promise<ModelInfo[]>;
  generate(req: ImageRequest, ctx: CallContext): Promise<ImageResponse>;
}

/* ------------------------------ (3) Decision AI ------------------------------ */

export type DecisionOption = { id: string; description?: string };
export type DecisionRequest = { model: string; question: string; options: DecisionOption[]; context?: string };
/** `choice` is always one of the option ids. */
export type DecisionResponse = { choice: string; reason: string; confidence?: number };

/**
 * A router / judge: picks one option and says why. Planned callers (none wired yet): choosing the agent
 * or model for a chat task, picking the best of several generated variants, triaging review comments.
 */
export interface DecisionAdapter {
  defaultModel?: string;
  listModels(ctx: CallContext): Promise<ModelInfo[]>;
  decide(req: DecisionRequest, ctx: CallContext): Promise<DecisionResponse>;
}

export type CapabilityAdapters = { llm: LlmAdapter; image: ImageAdapter; decision: DecisionAdapter };

/* ------------------------------ provider module ------------------------------ */

/** One aggregator / vendor: its identity, a key check, and the capabilities it serves. */
export type ProviderModule = Omit<ProviderInfo, 'capabilities'> & {
  /** Cheap authenticated call that spends no credits; throws ProviderError('AUTH') on a bad key. Returns a status line. */
  verifyKey(ctx: CallContext): Promise<string>;
  llm?: LlmAdapter;
  image?: ImageAdapter;
  decision?: DecisionAdapter;
};

export const capabilitiesOf = (m: ProviderModule): Capability[] => (['llm', 'image', 'decision'] as const).filter((c) => !!m[c]);

/* ---------------------------------- errors ---------------------------------- */

export type ProviderErrorKind = 'NO_KEY' | 'NOT_CONFIGURED' | 'UNSUPPORTED' | 'AUTH' | 'CREDITS' | 'RATE_LIMIT' | 'TIMEOUT' | 'NETWORK' | 'BAD_RESPONSE' | 'PROVIDER' | 'CANCELLED';

/** Every failure of the layer; `code` (`PROVIDER_<KIND>`) is what RPC clients see. Messages never contain a key. */
export class ProviderError extends Error {
  readonly code: string;
  constructor(readonly kind: ProviderErrorKind, message: string, readonly status?: number) {
    super(message);
    this.name = 'ProviderError';
    this.code = `PROVIDER_${kind}`;
  }
}
