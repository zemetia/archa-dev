import {
  type GlossaryDomain,
  type GlossaryEntry,
  type GlossaryListResult,
  type GlossarySummary,
  getPlatform,
} from '@archa/platform';

/** Enough for every entry: the modal virtualizes the list, so it shows a whole domain. */
export const GLOSSARY_LIST_LIMIT = 2000;

export function searchGlossary(
  query: string,
  domain?: GlossaryDomain,
  category?: string,
  limit = GLOSSARY_LIST_LIMIT,
): Promise<GlossarySummary[]> {
  return getPlatform().glossary.search(query, domain, category, limit);
}

export function getGlossaryEntries(ids: string[]): Promise<GlossaryEntry[]> {
  return getPlatform().glossary.get(ids);
}

export function listGlossaryCategories(domain?: GlossaryDomain): Promise<GlossaryListResult> {
  return getPlatform().glossary.list(domain);
}
