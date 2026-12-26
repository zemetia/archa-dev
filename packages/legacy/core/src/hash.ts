import { isContainer, type Node } from '@archa/schema';
import type { ArchaDocument } from './document';

const EXCLUDED = new Set(['children', 'name', 'meta', 'locked', 'parentId', 'id']);

/** FNV-1a 32-bit, hex. Not cryptographic: a collision only costs a stale cache entry. */
function fnv1a(s: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return (h >>> 0).toString(16).padStart(8, '0');
}

/** Strings longer than this (inlined data URLs, pasted SVG) are digested once and memoised instead of re-walked on every rehash. */
export const LONG_STRING = 512;
const LONG_MAX_ENTRIES = 256;
const longDigests = new Map<string, string>();

/** `JSON.stringify` stand-in for long strings; V8 caches the string's own hash, so a repeat lookup of the same string is O(1). */
function longDigest(s: string): string {
  let d = longDigests.get(s);
  if (d === undefined) {
    d = `~${s.length}:${fnv1a(s)}`;
    if (longDigests.size >= LONG_MAX_ENTRIES)
      longDigests.delete(longDigests.keys().next().value as string);
    longDigests.set(s, d);
  }
  return d;
}

function canonical(v: unknown): string {
  if (typeof v === 'string' && v.length > LONG_STRING) return longDigest(v);
  if (typeof v === 'number') return Number.isInteger(v) ? String(v) : v.toFixed(4);
  if (Array.isArray(v)) return `[${v.map(canonical).join(',')}]`;
  if (v && typeof v === 'object') {
    return `{${Object.keys(v)
      .sort()
      .map((k) => `${k}:${canonical((v as Record<string, unknown>)[k])}`)
      .join(',')}}`;
  }
  return JSON.stringify(v);
}

export function selfHash(node: Node): string {
  const visible: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(node)) if (!EXCLUDED.has(k)) visible[k] = v;
  return fnv1a(canonical(visible));
}

const subtreeHashCache = new WeakMap<
  ArchaDocument,
  { revision: number; hashes: Map<string, string> }
>();

function cacheFor(doc: ArchaDocument): Map<string, string> {
  let bucket = subtreeHashCache.get(doc);
  if (!bucket || bucket.revision !== doc.revision) {
    bucket = { revision: doc.revision, hashes: new Map() };
    subtreeHashCache.set(doc, bucket);
  }
  return bucket.hashes;
}

/**
 * Drops memoised `subtreeHash` entries for a document. With `ids`, removes those nodes and their
 * ancestors (and descendants when `includeDescendants` is true); without `ids`, clears every entry for `doc`.
 */
export function invalidateSubtreeHash(
  doc: ArchaDocument,
  ids?: Iterable<string>,
  includeDescendants = false,
): void {
  const bucket = subtreeHashCache.get(doc);
  if (!bucket) return;
  if (!ids) {
    bucket.hashes.clear();
    return;
  }
  for (const id of ids) {
    if (includeDescendants) {
      for (const n of doc.walk(id)) {
        bucket.hashes.delete(n.id);
      }
    }
    let cur: string | null = id;
    while (cur) {
      bucket.hashes.delete(cur);
      cur = doc.get(cur)?.parentId ?? null;
    }
  }
}

/** Like subtreeHash but ignores the root's own position — a moved frame keeps its cached bitmap. */
export function contentHash(doc: ArchaDocument, id: string): string {
  const n = doc.get(id);
  if (!n) return '0';
  const kids = isContainer(n) ? n.children.map((c) => subtreeHash(doc, c)).join('') : '';
  return fnv1a(selfHash({ ...n, x: 0, y: 0 }) + kids);
}

/** Merkle hash of a node and its subtree (blueprint DOCUMENT_MODEL/04), memoised per `(doc, revision, id)`. */
export function subtreeHash(doc: ArchaDocument, id: string): string {
  const cache = cacheFor(doc);
  const cached = cache.get(id);
  if (cached !== undefined) return cached;
  const n = doc.get(id);
  if (!n) return '0';
  const kids = isContainer(n) ? n.children.map((c) => subtreeHash(doc, c)).join('') : '';
  const h = fnv1a(selfHash(n) + kids);
  cache.set(id, h);
  return h;
}
