#!/usr/bin/env node
// Enforces the module boundaries from docs/blueprint/02-module-boundaries.md (R1-R3, R5, R11, T1-T3, T5).
// Rust half needs only cargo; the TypeScript half needs only node (`--ts-only` / `--rust-only` run one half).
// Exits 1 and lists every violation.
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(fileURLToPath(new URL('..', import.meta.url)));
const errors = [];

// The intended dependency graph (docs/blueprint/02-module-boundaries.md, rules R3 and R5): the workspace crates each
// crate may depend on directly. Front ends (desktop, cli, mcp) reach domain code through archa-api only; domain crates
// only along core <- models <- {export, tools, storage}, database <- storage. Adding an edge means editing this table
// AND that document (an ADR if it changes a rule).
const ALLOWED = {
  'archa-core': [],
  'archa-models': ['archa-core'],
  'archa-database': [],
  'archa-storage': ['archa-core', 'archa-models', 'archa-database'],
  'archa-export': ['archa-core', 'archa-models'],
  'archa-imaging': [],
  'archa-video': ['archa-core'],
  'archa-assets': [],
  'archa-glossary': [],
  'archa-ai': [],
  'archa-tools': ['archa-core', 'archa-models'],
  'archa-api': [
    'archa-core',
    'archa-models',
    'archa-storage',
    'archa-export',
    'archa-imaging',
    'archa-glossary',
    'archa-ai',
    'archa-tools',
    'archa-video',
    'archa-assets',
  ],
  'archa-mcp': ['archa-api'],
  'archa-tauri-browser': ['archa-tools'], // implements the BrowserControl trait
  'archa-desktop': ['archa-api', 'archa-tauri-browser'],
  'archa-cli': ['archa-api', 'archa-mcp'],
};

const isTauri = (name) => name === 'tauri' || name.startsWith('tauri-plugin-');

function checkRust() {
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

    // R1: tauri only in apps/desktop and crates/tauri/*.
    const mayUseTauri = dir === 'apps/desktop' || dir.startsWith('crates/tauri/');
    if (!mayUseTauri) {
      for (const d of direct.filter(isTauri))
        errors.push(`${p.name} (${dir}) depends on ${d}; only apps/desktop and crates/tauri/* may`);
    }
    // Everything except the shell and crates/tauri/* stays tauri-free, even transitively (R2).
    if (!mayUseTauri) {
      const hit = reaches(p.id, (q) => isTauri(q.name));
      if (hit)
        errors.push(`${p.name} (${dir}) reaches ${hit.name} transitively; it must stay tauri-free`);
      for (const d of direct) {
        const w = byName.get(d);
        if (w && dirOf(w).startsWith('crates/tauri/'))
          errors.push(`${p.name} depends on ${d}; only apps/desktop may use crates/tauri`);
      }
    }

    // Rules R3/R5: only the edges listed in ALLOWED (which also keeps front ends behind archa-api).
    const allowed = ALLOWED[p.name];
    if (!allowed) {
      errors.push(`${p.name} (${dir}) is not in ALLOWED; add its permitted workspace dependencies`);
      continue;
    }
    for (const d of direct.filter((n) => byName.has(n) && !allowed.includes(n))) {
      errors.push(
        `${p.name} depends on ${d}; allowed workspace deps: ${allowed.join(', ') || 'none'}`,
      );
    }
  }

  // A cycle among workspace crates would also show up above, but name it explicitly.
  const state = new Map();
  function visit(name, trail) {
    if (state.get(name) === 'done') return;
    if (state.get(name) === 'active') {
      errors.push(`dependency cycle: ${[...trail, name].join(' -> ')}`);
      return;
    }
    state.set(name, 'active');
    for (const d of byName.get(name)?.dependencies.map((x) => x.name) ?? [])
      if (byName.has(d)) visit(d, [...trail, name]);
    state.set(name, 'done');
  }
  for (const name of byName.keys()) visit(name, []);

  checkUnsafe(byName, dirOf);
  checkPluginsIsolation();
  return byName.size;
}

// First-party plugins under `plugins/` are built and packaged separately; they must never enter the
// core Rust workspace or the Tauri desktop installer bundle.
function checkPluginsIsolation() {
  const rootCargo = readFileSync(resolve(root, 'Cargo.toml'), 'utf8');
  if (/["']plugins\//.test(rootCargo)) {
    errors.push('Cargo.toml must not include plugins/ in workspace members');
  }
  const tauriConfPath = resolve(root, 'apps/desktop/tauri.conf.json');
  if (existsSync(tauriConfPath)) {
    const tauriConf = readFileSync(tauriConfPath, 'utf8');
    if (/plugins\//.test(tauriConf)) {
      errors.push('apps/desktop/tauri.conf.json must not bundle anything from plugins/');
    }
  }
  for (const dir of ['apps/desktop/src', 'crates/common', 'crates/tauri']) {
    if (!existsSync(resolve(root, dir))) continue;
    for (const file of rustFiles(dir)) {
      const text = readFileSync(resolve(root, file), 'utf8');
      if (/\binclude_(?:str|bytes)!\s*\([^)]*plugins\//.test(text)) {
        errors.push(`${file}: must not embed files from plugins/ into the core binary`);
      }
    }
  }
}

// R11 (CLAUDE.md rule 9, ADR-0006): `unsafe` exists in exactly one file, and every block there explains itself.
// The compiler enforces the same through lints; this also catches an `#[allow(unsafe_code)]` sneaked in elsewhere and
// a crate that stopped inheriting the workspace lints.
const UNSAFE_FILE = 'crates/tauri/archa-tauri-browser/src/native.rs';
const UNSAFE_CRATE = 'archa-tauri-browser';

function rustFiles(dir) {
  const out = [];
  for (const entry of readdirSync(resolve(root, dir), { withFileTypes: true })) {
    const rel = `${dir}/${entry.name}`;
    if (entry.isDirectory()) {
      if (!['target', 'node_modules', 'gen'].includes(entry.name)) out.push(...rustFiles(rel));
    } else if (entry.name.endsWith('.rs')) out.push(rel);
  }
  return out;
}

function checkUnsafe(byName, dirOf) {
  const inheritsLints = /\[lints\]\s*\r?\n\s*workspace\s*=\s*true/;
  const usesUnsafe = /\bunsafe\b|unsafe_code/;
  const unsafeSite = /\bunsafe\s*(\{|fn\b|impl\b)/;
  for (const p of byName.values()) {
    const dir = dirOf(p);
    const manifest = readFileSync(resolve(root, dir, 'Cargo.toml'), 'utf8');
    if (p.name !== UNSAFE_CRATE && !inheritsLints.test(manifest)) {
      errors.push(
        `${p.name} must inherit the workspace lints ([lints] workspace = true; unsafe is forbidden there)`,
      );
    }
    for (const file of rustFiles(dir)) {
      const lines = readFileSync(resolve(root, file), 'utf8').split(/\r?\n/);
      const code = lines.map((l) => l.replace(/\/\/.*$/, ''));
      if (file !== UNSAFE_FILE) {
        if (code.some((l) => usesUnsafe.test(l)))
          errors.push(`${file}: unsafe is only allowed in ${UNSAFE_FILE} (ADR-0006)`);
        continue;
      }
      code.forEach((l, i) => {
        if (!unsafeSite.test(l)) return;
        const before = lines.slice(Math.max(0, i - 3), i + 1).join('\n');
        if (!/SAFETY:/.test(before))
          errors.push(`${file}:${i + 1}: unsafe without a // SAFETY: comment (ADR-0006)`);
      });
    }
  }
}

// ---------------------------------------------------------------------------------------------------------------
// TypeScript boundaries (T1, T2, T3, T5): static text checks, no compiler needed. Biome's noRestrictedImports
// (biome.json) catches the same imports in the editor; this step also covers `window.archa` and deep feature imports
// resolved from relative paths, and fails CI without needing the Biome binary.
// ---------------------------------------------------------------------------------------------------------------
const UI_SRC = 'apps/desktop/ui/src';
const KIT_SRC = 'packages/ui-kit/src';
const IMPORT_RE =
  /\bfrom\s*['"]([^'"]+)['"]|\bimport\s*\(\s*['"]([^'"]+)['"]\s*\)|\bimport\s+['"]([^'"]+)['"]/g;
const GLOBAL_RE = /\bwindow\.(?:archa|__TAURI\w*)|\bglobalThis\.archa|__TAURI_INTERNALS__/;

function listSources(dir) {
  const out = [];
  const abs = resolve(root, dir);
  if (!existsSync(abs)) return out;
  for (const entry of readdirSync(abs, { withFileTypes: true })) {
    if (['node_modules', 'dist', 'generated'].includes(entry.name)) continue;
    const rel = `${dir}/${entry.name}`;
    if (entry.isDirectory()) out.push(...listSources(rel));
    else if (/\.(ts|tsx)$/.test(entry.name)) out.push(rel);
  }
  return out;
}

function checkTypeScript() {
  const files = [...listSources(UI_SRC), ...listSources(KIT_SRC)];
  for (const file of files) {
    const text = readFileSync(resolve(root, file), 'utf8');
    const inKit = file.startsWith(`${KIT_SRC}/`);
    const feature = file.match(/^apps\/desktop\/ui\/src\/features\/([^/]+)\//)?.[1] ?? null;
    const isFeatureApi = /\/features\/[^/]+\/api\//.test(`/${file}`);
    // TAURI-PORT temporary exception: copied Electron UI under src/legacy/ reaches the stubbed bridge via @archa/platform
    // until migrated into features/*/api/ (documented in docs/knowledge/ui-port-map.md). T1 still applies here.
    const isLegacyUi = file.startsWith('apps/desktop/ui/src/legacy/');

    if (GLOBAL_RE.test(text))
      errors.push(`${file}: uses window.archa / __TAURI*; go through getPlatform() (T1)`);

    for (const m of text.matchAll(IMPORT_RE)) {
      const spec = m[1] ?? m[2] ?? m[3];
      if (spec.startsWith('@tauri-apps/') || spec === 'electron' || spec.startsWith('electron/'))
        errors.push(`${file}: imports ${spec}; only packages/platform may (T1)`);
      if (spec === '@archa/platform' && !isFeatureApi && !isLegacyUi)
        errors.push(`${file}: imports @archa/platform; only features/*/api/** may (T3)`);
      if (inKit && spec === '@archa/platform')
        errors.push(`${file}: ui-kit must not depend on the platform adapter (T5)`);
      if (!spec.startsWith('.')) continue;

      const target = relative(root, resolve(root, dirname(file), spec))
        .split(sep)
        .join('/');
      if (inKit && !target.startsWith(`${KIT_SRC}/`))
        errors.push(`${file}: ui-kit imports ${spec}, which is outside packages/ui-kit/src (T5)`);
      const hit = target.match(/^apps\/desktop\/ui\/src\/features\/([^/]+)(?:\/(.*))?$/);
      if (hit && hit[1] !== feature && hit[2] && !/^index(\.tsx?)?$/.test(hit[2]))
        errors.push(
          `${file}: imports ${spec}, a deep path into feature "${hit[1]}"; use features/${hit[1]}/index.ts (T2)`,
        );
    }
  }
  return files.length;
}

const args = new Set(process.argv.slice(2));
const parts = [];
if (!args.has('--rust-only')) parts.push(`${checkTypeScript()} TS files`);
if (!args.has('--ts-only')) parts.push(`${checkRust()} workspace crates`);

if (errors.length) {
  console.error(`Boundary violations:\n  - ${errors.join('\n  - ')}`);
  process.exit(1);
}
console.log(`boundaries ok (${parts.join(', ')} checked)`);
