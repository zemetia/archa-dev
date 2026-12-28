#!/usr/bin/env node
// Builds the bundled sidecar binaries (`archa` from `apps/cli` and `archa-mcp` from `apps/mcp`)
// and places them at Tauri's externalBin paths (`apps/desktop/binaries/<name>-<target-triple>[.exe]`).
//
// Respects:
//   - CARGO_TARGET_DIR (defaults to <repo>/target)
//   - TAURI_ENV_TARGET_TRIPLE / CARGO_BUILD_TARGET (defaults to rustc host triple)
//   - TAURI_ENV_DEBUG=true or --debug (builds debug profile instead of release)

import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '..');

const SIDECARS = [
  { pkg: 'archa-cli', bin: 'archa' },
  { pkg: 'archa-mcp', bin: 'archa-mcp' },
];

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

const cargoArgs = ['build'];
for (const { pkg, bin } of SIDECARS) {
  cargoArgs.push('-p', pkg, '--bin', bin);
}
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

const binDir = explicitTarget
  ? path.join(targetRoot, explicitTarget, profileDir)
  : path.join(targetRoot, profileDir);

const outDir = path.join(repoRoot, 'apps', 'desktop', 'binaries');
mkdirSync(outDir, { recursive: true });

for (const { bin } of SIDECARS) {
  const builtBin = path.join(binDir, `${bin}${exeSuffix}`);
  const outBin = path.join(outDir, `${bin}-${targetTriple}${exeSuffix}`);
  copyFileSync(builtBin, outBin);
  console.log(`[build-cli-sidecar] copied ${builtBin} -> ${outBin}`);
}
