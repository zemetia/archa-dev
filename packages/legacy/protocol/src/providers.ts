import { z } from 'zod';

/* ----------------------------------------------------------------------------
 * AI provider layer (blueprint AI_PROVIDERS): API aggregators such as OpenRouter that ArchaDev calls
 * directly, next to the agent CLIs. Three separate capabilities, each with its own interface,
 * registry and settings slot. Types and zod params shared by the core host, the app and `archa mcp`.
 * API keys never appear here: the protocol only says whether a key is set and where it lives.
 * ------------------------------------------------------------------------- */

export const CAPABILITIES = ['llm', 'image', 'decision'] as const;
/** llm = chat/completion; image = image generation; decision = a router/judge model that picks between options. */
export type Capability = (typeof CAPABILITIES)[number];
export const CAPABILITY_LABEL: Record<Capability, string> = { llm: 'LLM', image: 'Image generator', decision: 'Decision AI' };

/** One adapter (an aggregator or a direct vendor API). */
export type ProviderInfo = {
  id: string;
  name: string;
  /** Capabilities this provider registered an adapter for. */
  capabilities: Capability[];
  /** Where a person creates a key. */
  keyUrl?: string;
  /** Placeholder for the key field, e.g. "sk-or-v1-…". */
  keyHint?: string;
  /** Environment variables read when no key is stored (headless, CI). */
  envKeys: string[];
};

export type KeySource = 'vault' | 'env' | null;

export type ProviderStatus = ProviderInfo & { hasKey: boolean; keySource: KeySource };

/** The provider + model chosen for one capability; null = not set up. */
export type CapabilitySetting = { provider: string | null; model: string | null };

export type ProvidersOverview = {
  providers: ProviderStatus[];
  settings: Record<Capability, CapabilitySetting>;
  /** Where keys are kept on this machine (e.g. "Windows Credential Manager"). */
  vault: string;
};

export type ModelInfo = {
  id: string;
  name: string;
  description?: string;
  contextLength?: number;
  /** USD per token / per image as the provider reports it (strings, unparsed). */
  pricing?: { prompt?: string; completion?: string; image?: string };
};

export type ProviderTestResult = { ok: boolean; message: string; latencyMs: number; models?: number };

/* --------------------------------- params --------------------------------- */

const providerId = z.string().regex(/^[a-z0-9][a-z0-9-]{0,39}$/, 'Provider ids use lowercase letters, digits and dashes');
const capability = z.enum(CAPABILITIES);
/** Model ids as aggregators spell them: `vendor/model:variant`. */
export const modelIdSchema = z.string().trim().min(1).max(200).regex(/^[A-Za-z0-9][A-Za-z0-9._:/@+-]*$/, 'Not a model id');

export const providerParams = {
  models: z.object({ provider: providerId, capability, refresh: z.boolean().optional() }),
  setKey: z.object({ provider: providerId, key: z.string().trim().min(8).max(512).regex(/^[^\s]+$/, 'A key has no spaces').nullable() }),
  select: z.object({ capability, provider: providerId.nullable(), model: modelIdSchema.nullable() }),
  /** Checks the stored key (or `key`, before saving it) and, with capability + model, that the model exists. */
  test: z.object({ provider: providerId, key: z.string().trim().max(512).optional(), capability: capability.optional(), model: modelIdSchema.optional() }),
};

const chatMessage = z.object({ role: z.enum(['system', 'user', 'assistant']), content: z.string().max(400_000) });
export const llmCompleteParams = z.object({
  messages: z.array(chatMessage).min(1).max(200),
  /** Overrides the model chosen in Settings (same provider). */
  model: modelIdSchema.optional(),
  temperature: z.number().min(0).max(2).optional(),
  maxTokens: z.number().int().min(1).max(200_000).optional(),
});
export type LlmCompleteParams = z.infer<typeof llmCompleteParams>;
export type LlmCompleteResult = { text: string; provider: string; model: string; usage?: { inputTokens?: number; outputTokens?: number } };

export const decideParams = z.object({
  question: z.string().min(1).max(20_000),
  options: z.array(z.object({ id: z.string().min(1).max(100), description: z.string().max(2000).optional() })).min(2).max(50),
  context: z.string().max(100_000).optional(),
  model: modelIdSchema.optional(),
});
export type DecideParams = z.infer<typeof decideParams>;
export type DecideResult = { choice: string; reason: string; confidence?: number; provider: string; model: string };

/** Transparent-background options shared by generate_image and place_image (blueprint RENDERING/07). */
export const transparentInputShape = {
  transparent: z.boolean().optional().describe('Key the flat background colour out so the picture has a transparent background (prompt for a plain #00FF00 backdrop first; read_skill design-transparent). Falls back to the on-device Remove background model when the edge is not a flat colour'),
  keyColor: z.string().max(20).optional().describe('transparent: the backdrop colour — green | magenta | blue | #rrggbb | auto (default: sampled from the picture edge)'),
  keyTolerance: z.number().min(1).max(100).optional().describe('transparent: how far from the backdrop colour still counts as background (default 40)'),
  keyFeather: z.number().min(0).max(8).optional().describe('transparent: pixels of edge softening and fringe removal (default 1)'),
  keyDespill: z.boolean().optional().describe('transparent: remove the backdrop colour from the subject edges (default true)'),
};
export type KeyParams = { color?: string; tolerance?: number; feather?: number; despill?: boolean };
/** The four key fields of a tool call as one options object. */
export const keyParamsOf = (p: { keyColor?: string; keyTolerance?: number; keyFeather?: number; keyDespill?: boolean }): KeyParams => ({
  ...(p.keyColor ? { color: p.keyColor } : {}), ...(p.keyTolerance !== undefined ? { tolerance: p.keyTolerance } : {}),
  ...(p.keyFeather !== undefined ? { feather: p.keyFeather } : {}), ...(p.keyDespill !== undefined ? { despill: p.keyDespill } : {}),
});

export const ASPECT_RATIOS = ['1:1', '2:3', '3:2', '3:4', '4:3', '4:5', '5:4', '9:16', '16:9', '21:9'] as const;

/** `generate_image`: a prompt → a picture on the canvas (same placement fields as place_image). */
export const generateImageInputShape = {
  prompt: z.string().trim().min(1).max(8000).describe('What to draw: subject, style, light, composition. Write it like a photo/art brief, no UI text unless wanted'),
  aspectRatio: z.enum(ASPECT_RATIOS).optional().describe('Shape of the picture (default 1:1, or the width/height ratio when both are given)'),
  model: modelIdSchema.optional().describe('Image model id; default = the one chosen in Settings → Model APIs'),
  reference: z.array(z.string().max(8_000_000)).max(4).optional().describe('Optional input pictures to edit or follow (data: URLs or absolute file paths)'),
  fillOf: z.string().max(200).optional().describe('Put the picture into this frame/rect\'s fills (a background) instead of a new layer'),
  parent: z.string().max(200).optional().describe('Frame id or unique name to place it in; default the page (an empty spot)'),
  x: z.number().optional(), y: z.number().optional(),
  width: z.number().positive().max(20_000).optional().describe('Size on the canvas; one side alone keeps the aspect ratio'),
  height: z.number().positive().max(20_000).optional(),
  fit: z.enum(['crop', 'fit', 'fill']).optional().describe('How the picture fills the box (default crop)'),
  cornerRadius: z.number().min(0).max(10_000).optional(),
  name: z.string().max(200).optional().describe('Layer name'),
  ...transparentInputShape,
};
export const generateImageSchema = z.object({ docId: z.string().optional(), ...generateImageInputShape });
export type GenerateImageParams = z.infer<typeof generateImageSchema>;

export const GENERATE_IMAGE_DOC = 'Generate a new picture from a text prompt with the image model the person chose in Settings → Model APIs (OpenRouter and other aggregators), save it into the document\'s asset folder and place it on the canvas as an image layer. Replies like execute (id, screenshot, issues). Use it for illustrations, hero art, textures and product shots that do not exist on the web; use place_image for real photos and logos. Pass fillOf: <frame> to make it a frame background. For a cut-out with a transparent background (product, character, sticker) prompt for a flat solid #00FF00 backdrop and pass transparent: true (read_skill design-transparent). Costs the person API credits: generate once per need, not variations unless asked.';
