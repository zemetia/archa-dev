#!/usr/bin/env node
// Builds the `archa` CLI binary from `apps/cli` and places it at the Tauri externalBin
// sidecar path (`apps/desktop/binaries/archa-<target-triple>[.exe]`).
//
// Respects:
//   - CARGO_TARGET_DIR (defaults to <repo>/target)
//   - TAURI_ENV_TARGET_TRIPLE / CARGO_BUILD_TARGET (defaults to rustc host triple)
//   - TAURI_ENV_DEBUG=true (builds debug profile instead of release)

import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..');

function detectHostTriple() {
  const out = execFileSync('rustc', ['-vV'], { encoding: 'utf8' });
  const match = /^host:\s*(\S+)/m.exec(out);
  if (!match) {
    throw new Error('Could not determine Rust host triple from `rustc -vV`.');
  }
  return match[1];
}

const explicitTarget = process.env.TAURI_ENV_TARGET_TRIPLE || process.env.CARGO_BUILD_TARGET || '';
const targetTriple = explicitTarget || detectHostTriple();
const isDebug = process.env.TAURI_ENV_DEBUG === 'true' || process.argv.includes('--debug');
const profileDir = isDebug ? 'debug' : 'release';
const exeSuffix = targetTriple.includes('windows') ? '.exe' : '';

const cargoArgs = ['build', '-p', 'archa-cli', '--bin', 'archa'];
if (!isDebug) cargoArgs.push('--release');
if (explicitTarget) cargoArgs.push('--target', explicitTarget);

console.log(`[build-cli-sidecar] cargo ${cargoArgs.join(' ')}`);
execFileSync('cargo', cargoArgs, {
  cwd: repoRoot,
  stdio: 'inherit',
});

const targetRoot = process.env.CARGO_TARGET_DIR
  ? path.resolve(process.env.CARGO_TARGET_DIR)
  : path.join(repoRoot, 'target');

const builtBin = explicitTarget
  ? path.join(targetRoot, explicitTarget, profileDir, `archa${exeSuffix}`)
  : path.join(targetRoot, profileDir, `archa${exeSuffix}`);

const outDir = path.join(repoRoot, 'apps', 'desktop', 'binaries');
const outBin = path.join(outDir, `archa-${targetTriple}${exeSuffix}`);

mkdirSync(outDir, { recursive: true });
copyFileSync(builtBin, outBin);
console.log(`[build-cli-sidecar] copied ${builtBin} -> ${outBin}`);
