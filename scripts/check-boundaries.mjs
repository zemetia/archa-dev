#!/usr/bin/env node
// Enforces the module boundaries from docs/blueprint/02-module-boundaries.md.
// Needs only cargo (no extra tools). Exits 1 and lists every violation.
import { execFileSync } from 'node:child_process';
import { relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(fileURLToPath(new URL('..', import.meta.url)));
const meta = JSON.parse(
  execFileSync(
    'cargo',
    ['metadata', '--format-version', '1', '--manifest-path', resolve(root, 'Cargo.toml')],
    {
      cwd: root,
      maxBuffer: 256 * 1024 * 1024,
    },
  ).toString(),
);

const ws = new Set(meta.workspace_members);
const pkgs = new Map(meta.packages.map((p) => [p.id, p]));
const byName = new Map(meta.packages.filter((p) => ws.has(p.id)).map((p) => [p.name, p]));
const dirOf = (p) => relative(root, resolve(p.manifest_path, '..')).split(sep).join('/');
const isTauri = (name) => name === 'tauri' || name.startsWith('tauri-plugin-');

// Direct workspace dependencies each "front end" crate may have (rule 2: everything goes through archa-api).
const FRONT_ENDS = {
  'archa-desktop': ['archa-api', 'archa-tauri-browser'],
  'archa-cli': ['archa-api', 'archa-mcp'],
  'archa-mcp': ['archa-api'],
};

const errors = [];

// Transitive closure over the resolved graph.
const edges = new Map(meta.resolve.nodes.map((n) => [n.id, n.deps.map((d) => d.pkg)]));
function reaches(id, test, seen = new Set()) {
  if (seen.has(id)) return null;
  seen.add(id);
  for (const next of edges.get(id) ?? []) {
    if (test(pkgs.get(next))) return pkgs.get(next);
    const hit = reaches(next, test, seen);
    if (hit) return hit;
  }
  return null;
}

for (const p of meta.packages.filter((x) => ws.has(x.id))) {
  const dir = dirOf(p);
  const direct = p.dependencies.map((d) => d.name);

  // Rule 1: tauri only in apps/desktop and crates/tauri/*.
  const mayUseTauri = dir === 'apps/desktop' || dir.startsWith('crates/tauri/');
  if (!mayUseTauri) {
    for (const d of direct.filter(isTauri))
      errors.push(`${p.name} (${dir}) depends on ${d}; only apps/desktop and crates/tauri/* may`);
  }
  if (dir.startsWith('crates/common/')) {
    const hit = reaches(p.id, (q) => isTauri(q.name));
    if (hit)
      errors.push(`${p.name} reaches ${hit.name} transitively; crates/common must stay tauri-free`);
    for (const d of direct) {
      const w = byName.get(d);
      if (w && dirOf(w).startsWith('crates/tauri/'))
        errors.push(`${p.name} depends on ${d}; crates/common must not use crates/tauri`);
    }
  }

  // Rule 2: front ends go through archa-api.
  const allowed = FRONT_ENDS[p.name];
  if (allowed) {
    for (const d of direct.filter((n) => byName.has(n) && !allowed.includes(n))) {
      errors.push(`${p.name} depends on ${d}; allowed workspace deps: ${allowed.join(', ')}`);
    }
  }
}

if (errors.length) {
  console.error(`Boundary violations:\n  - ${errors.join('\n  - ')}`);
  process.exit(1);
}
console.log(`boundaries ok (${byName.size} workspace crates checked)`);
