import { ProviderError, type DecisionAdapter, type DecisionRequest, type DecisionResponse, type LlmAdapter } from './types';

/*
 * Decision AI on top of any LLM adapter (blueprint AI_PROVIDERS/04): one JSON-only completion that must
 * name one of the given option ids. A provider with a native router/judge endpoint registers its own
 * DecisionAdapter instead.
 */

const SYSTEM = 'You are a decision model inside a design tool. Choose exactly one option. Reply with JSON only: {"choice":"<option id>","reason":"<one sentence>","confidence":<0..1>}.';

export function decisionPrompt(req: DecisionRequest): string {
  const options = req.options.map((o) => `- ${o.id}${o.description ? `: ${o.description}` : ''}`).join('\n');
  return `${req.context ? `Context:\n${req.context}\n\n` : ''}Question: ${req.question}\n\nOptions:\n${options}`;
}

/** Reads the model's reply into a decision; the choice must be one of the option ids. */
export function parseDecision(text: string, req: DecisionRequest): DecisionResponse {
  const ids = req.options.map((o) => o.id);
  const json = text.match(/\{[\s\S]*\}/)?.[0];
  if (json) {
    try {
      const j = JSON.parse(json) as { choice?: unknown; reason?: unknown; confidence?: unknown };
      const choice = typeof j.choice === 'string' ? ids.find((id) => id.toLowerCase() === (j.choice as string).trim().toLowerCase()) : undefined;
      if (choice) {
        const confidence = typeof j.confidence === 'number' && j.confidence >= 0 && j.confidence <= 1 ? j.confidence : undefined;
        return { choice, reason: typeof j.reason === 'string' ? j.reason : '', ...(confidence !== undefined ? { confidence } : {}) };
      }
    } catch { /* fall through */ }
  }
  // Exactly one option id named in plain text still counts.
  const named = ids.filter((id) => new RegExp(`\\b${id.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\b`, 'i').test(text));
  if (named.length === 1) return { choice: named[0]!, reason: text.trim().slice(0, 300) };
  throw new ProviderError('BAD_RESPONSE', `Decision model did not pick one of: ${ids.join(', ')}`);
}

export function decisionFromLlm(llm: LlmAdapter, defaultModel = llm.defaultModel): DecisionAdapter {
  return {
    defaultModel,
    listModels: (ctx) => llm.listModels(ctx),
    async decide(req, ctx) {
      const r = await llm.complete({
        model: req.model, temperature: 0, maxTokens: 300,
        messages: [{ role: 'system', content: SYSTEM }, { role: 'user', content: decisionPrompt(req) }],
      }, ctx);
      return parseDecision(r.text, req);
    },
  };
}
