import { ProviderError, type CallContext } from './types';

/*
 * JSON over HTTP for provider adapters (blueprint AI_PROVIDERS/01 → Errors and timeouts): maps status
 * codes to ProviderError kinds, turns an abort into TIMEOUT / CANCELLED, and scrubs the key from any
 * text that could end up in a message or a log.
 */

/** Removes the key (and anything that looks like a bearer token) from text. */
export function redact(text: string, key?: string): string {
  let out = key && key.length >= 8 ? text.split(key).join('***') : text;
  out = out.replace(/(Bearer\s+)[^\s"']+/gi, '$1***').replace(/\bsk-[A-Za-z0-9_-]{8,}/g, 'sk-***');
  return out;
}

function kindForStatus(status: number): ProviderError['kind'] {
  if (status === 401 || status === 403) return 'AUTH';
  if (status === 402) return 'CREDITS';
  if (status === 429) return 'RATE_LIMIT';
  if (status === 408 || status === 504) return 'TIMEOUT';
  return 'PROVIDER';
}

const HINT: Partial<Record<ProviderError['kind'], string>> = {
  AUTH: 'The API key was refused — check it in Settings → Model APIs.',
  CREDITS: 'The account is out of credits.',
  RATE_LIMIT: 'Rate limited — wait a moment and try again.',
};

/** The provider's own error text from a JSON or plain body, short. */
function bodyMessage(body: string): string {
  try {
    const j = JSON.parse(body) as { error?: { message?: unknown; metadata?: { raw?: unknown } } | string; message?: unknown };
    const e = typeof j.error === 'string' ? j.error : j.error?.message ?? j.message;
    if (typeof e === 'string' && e) return e;
  } catch { /* not JSON */ }
  return body.trim().slice(0, 300);
}

export type RequestOptions = { method?: 'GET' | 'POST'; headers?: Record<string, string>; body?: unknown };

export async function requestJson<T>(url: string, opts: RequestOptions, ctx: CallContext, label: string): Promise<T> {
  let res: Response;
  try {
    res = await ctx.fetch(url, {
      method: opts.method ?? (opts.body === undefined ? 'GET' : 'POST'),
      headers: { Accept: 'application/json', ...(opts.body === undefined ? {} : { 'Content-Type': 'application/json' }), ...opts.headers },
      body: opts.body === undefined ? undefined : JSON.stringify(opts.body),
      signal: ctx.signal,
    });
  } catch (e) {
    throw abortOr(e, ctx, label);
  }
  let text: string;
  try {
    text = await res.text();
  } catch (e) {
    throw abortOr(e, ctx, label);
  }
  if (!res.ok) {
    const kind = kindForStatus(res.status);
    const detail = redact(bodyMessage(text), ctx.apiKey) || res.statusText;
    throw new ProviderError(kind, `${label}: ${res.status} ${detail}${HINT[kind] ? ` ${HINT[kind]}` : ''}`, res.status);
  }
  try {
    return JSON.parse(text) as T;
  } catch {
    throw new ProviderError('BAD_RESPONSE', `${label}: the reply was not JSON`);
  }
}

function abortOr(e: unknown, ctx: CallContext, label: string): ProviderError {
  if (e instanceof ProviderError) return e;
  if (ctx.signal.aborted) {
    const reason = ctx.signal.reason as { name?: string } | undefined;
    return reason?.name === 'TimeoutError'
      ? new ProviderError('TIMEOUT', `${label}: no answer in time`)
      : new ProviderError('CANCELLED', `${label}: cancelled`);
  }
  return new ProviderError('NETWORK', `${label}: ${redact((e as Error)?.message ?? String(e), ctx.apiKey)}`);
}
