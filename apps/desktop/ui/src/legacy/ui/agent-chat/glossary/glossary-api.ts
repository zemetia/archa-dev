import {
  type GlossaryDomain,
  type GlossaryEntry,
  type GlossaryListResult,
  type GlossarySummary,
  getPlatform,
} from '@archa/platform';

export function searchGlossary(
  query: string,
  domain?: GlossaryDomain,
  category?: string,
  limit = 200,
): Promise<GlossarySummary[]> {
  return getPlatform().glossary.search(query, domain, category, limit);
}

export function getGlossaryEntries(ids: string[]): Promise<GlossaryEntry[]> {
  return getPlatform().glossary.get(ids);
}

export function listGlossaryCategories(domain?: GlossaryDomain): Promise<GlossaryListResult> {
  return getPlatform().glossary.list(domain);
}
