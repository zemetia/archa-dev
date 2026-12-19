import { createOpenRouter } from './openrouter';
import type { ProviderModule } from './types';

/*
 * The providers ArchaDev ships (blueprint AI_PROVIDERS/01 → Adding a provider). To add an aggregator:
 * write `./<name>.ts` exporting a ProviderModule factory, then add it to this list. The registry, the
 * Settings page, the RPC methods and the MCP tools pick it up from here.
 */
export function builtinProviders(): ProviderModule[] {
  return [createOpenRouter()];
}
