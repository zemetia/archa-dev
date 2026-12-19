#!/usr/bin/env node
/*
 * Publishes the built installer as a GitHub Release so installed apps can update themselves.
 * Run after `pnpm dist` on the release commit (blueprint BEST_PRACTICE/03). Uploads the three files the
 * updater needs, using the exact names inside latest.yml: ArchaDev-Setup-<v>.exe, its .blockmap and latest.yml.
 *
 *   node scripts/publish-release.mjs [--dry-run]
 *
 * Needs the `gh` CLI signed in with write access to zemetia/archa-dev. The release notes are the
 * CHANGELOG.md section of this version. An existing release for the tag gets its files replaced.
 */
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const dry = process.argv.includes('--dry-run');
const version = JSON.parse(readFileSync(join(root, 'apps/desktop/package.json'), 'utf8')).version;
const tag = `v${version}`;
const dir = join(root, 'apps/desktop/release');
const files = [`ArchaDev-Setup-${version}.exe`, `ArchaDev-Setup-${version}.exe.blockmap`, 'latest.yml'].map((f) => join(dir, f));

const missing = files.filter((f) => !existsSync(f));
if (missing.length) fail(`Missing build output (run \`pnpm dist\` first):\n  ${missing.join('\n  ')}`);

const latest = readFileSync(join(dir, 'latest.yml'), 'utf8');
if (!latest.split('\n').some((l) => l.trim() === `version: ${version}`)) fail(`latest.yml is not for version ${version}; rebuild with \`pnpm dist\`.`);
if (!latest.includes(`ArchaDev-Setup-${version}.exe`)) fail('latest.yml does not name the installer; rebuild with `pnpm dist`.');

const notes = changelogSection(readFileSync(join(root, 'CHANGELOG.md'), 'utf8'), version);
if (!notes) fail(`CHANGELOG.md has no "## [${version}]" section. Move [Unreleased] under it first.`);

const gh = (...args) => execFileSync('gh', args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
const exists = (() => { try { gh('release', 'view', tag); return true; } catch { return false; } })();

console.log(`${exists ? 'Updating' : 'Creating'} release ${tag} with:\n  ${files.join('\n  ')}`);
if (dry) { console.log(`\n--dry-run: nothing uploaded.\n\n${notes}`); process.exit(0); }

if (exists) {
  gh('release', 'upload', tag, ...files, '--clobber');
} else {
  gh('release', 'create', tag, ...files, '--title', `ArchaDev ${version}`, '--notes', notes, '--verify-tag');
}
console.log(`Published: https://github.com/zemetia/archa-dev/releases/tag/${tag}`);


/** The CHANGELOG.md text under `## [version]`, up to the next version heading. */
function changelogSection(text, v) {
  const lines = text.split('\n').map((l) => l.replace(/\r$/, ''));
  const start = lines.findIndex((l) => l.startsWith(`## [${v}]`));
  if (start < 0) return '';
  let end = lines.findIndex((l, i) => i > start && l.startsWith('## ['));
  if (end < 0) end = lines.length;
  return lines.slice(start + 1, end).join('\n').trim();
}

function fail(msg) { console.error(msg); process.exit(1); }
