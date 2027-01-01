import type { VideoProject } from '@archa/bindings';

/**
 * Three-way merge of a video project: `base` is what the studio last read from disk, `local` the studio's
 * unsaved copy, `theirs` what is on disk now (an agent edit). Changes made on one side only are all kept;
 * when both sides changed the same value differently the agent's value wins (its edit must never be lost)
 * and the clash is counted so the studio can say so.
 *
 * Objects merge key by key; arrays whose items all carry an `id` (tracks, clips, shots, effects,
 * transitions) merge item by item; any other value (numbers, strings, keyframe lists) is atomic.
 */
export interface MergeResult {
  project: VideoProject;
  /** Values both sides changed differently; the agent's value was kept for each. */
  clashes: number;
}

type Json = unknown;
type JsonObject = Record<string, Json>;
type WithId = JsonObject & { id: string };

function isObject(value: Json): value is JsonObject {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function isIdList(value: Json): value is WithId[] {
  return (
    Array.isArray(value) && value.every((item) => isObject(item) && typeof item.id === 'string')
  );
}

export function deepEqual(a: Json, b: Json): boolean {
  if (a === b) return true;
  if (Array.isArray(a)) {
    return Array.isArray(b) && a.length === b.length && a.every((item, i) => deepEqual(item, b[i]));
  }
  if (isObject(a) && isObject(b)) {
    const keysA = Object.keys(a).filter((k) => a[k] !== undefined);
    const keysB = Object.keys(b).filter((k) => b[k] !== undefined);
    return keysA.length === keysB.length && keysA.every((k) => deepEqual(a[k], b[k]));
  }
  return false;
}

class Merger {
  clashes = 0;

  value(base: Json, local: Json, theirs: Json): Json {
    if (deepEqual(local, theirs)) return local;
    if (deepEqual(base, local)) return theirs;
    if (deepEqual(base, theirs)) return local;
    if (isObject(base) && isObject(local) && isObject(theirs)) {
      return this.object(base, local, theirs);
    }
    if (isIdList(local) && isIdList(theirs) && (base === undefined || isIdList(base))) {
      return this.list(base ?? [], local, theirs);
    }
    this.clashes += 1;
    return theirs;
  }

  private object(base: JsonObject, local: JsonObject, theirs: JsonObject): JsonObject {
    const out: JsonObject = {};
    const keys = [...Object.keys(theirs), ...Object.keys(local).filter((k) => !(k in theirs))];
    for (const key of keys) {
      const merged = this.value(base[key], local[key], theirs[key]);
      if (merged !== undefined) out[key] = merged;
    }
    return out;
  }

  private list(base: WithId[], local: WithId[], theirs: WithId[]): WithId[] {
    const byId = (items: WithId[]) => new Map(items.map((item) => [item.id, item]));
    const b = byId(base);
    const l = byId(local);
    const out: WithId[] = [];
    // The agent's order first; each item merged with the studio's copy (a missing copy = deleted there).
    for (const item of theirs) {
      const merged = this.value(b.get(item.id), l.get(item.id), item);
      if (merged !== undefined) out.push(merged as WithId);
    }
    // Items the agent removed stay removed; a studio edit to one of them is a clash.
    for (const [id, baseItem] of b) {
      if (theirs.some((item) => item.id === id)) continue;
      const localItem = l.get(id);
      if (localItem !== undefined) this.value(baseItem, localItem, undefined);
    }
    // Items only the studio added, placed after the item they followed in the studio's list.
    local.forEach((item, index) => {
      if (b.has(item.id) || theirs.some((t) => t.id === item.id)) return;
      let at = 0;
      for (let i = index - 1; i >= 0; i -= 1) {
        const prevId = local[i]?.id;
        const found = out.findIndex((o) => o.id === prevId);
        if (found >= 0) {
          at = found + 1;
          break;
        }
      }
      out.splice(at, 0, item);
    });
    return out;
  }
}

export function mergeProjects(
  base: VideoProject,
  local: VideoProject,
  theirs: VideoProject,
): MergeResult {
  const merger = new Merger();
  const project = merger.value(base, local, theirs) as VideoProject;
  return { project, clashes: merger.clashes };
}
