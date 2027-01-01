import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build, type Plugin } from 'vite';

import {
  buildSandboxDocument,
  SANDBOX_DOCUMENT_PATH,
  SANDBOX_RUNTIME_PATH,
} from '../src/features/video-studio/engine/sandbox/sandboxDocument';

const here = dirname(fileURLToPath(import.meta.url));
const SANDBOX_DIR = resolve(here, '../src/features/video-studio/engine/sandbox');
const ENTRY = resolve(SANDBOX_DIR, 'runtime.entry.ts');

/** Bundles the sandbox runtime (three.js included) as ONE classic script: an iframe with an opaque origin can load it
 * without CORS, and no CDN is involved. */
async function bundleRuntime(): Promise<string> {
  const result = await build({
    configFile: false,
    logLevel: 'silent',
    build: {
      write: false,
      minify: true,
      target: 'es2022',
      lib: { entry: ENTRY, formats: ['iife'], name: 'ArchaSandbox', fileName: 'runtime' },
    },
  });
  const outputs = Array.isArray(result)
    ? result.flatMap((r) => ('output' in r ? r.output : []))
    : 'output' in result
      ? result.output
      : [];
  const chunk = outputs.find((o) => o.type === 'chunk');
  if (chunk?.type !== 'chunk') throw new Error('sandbox runtime bundle produced no chunk');
  return chunk.code;
}

export function sandboxRuntimePlugin(): Plugin {
  let cached: Promise<string> | null = null;
  return {
    name: 'archa-sandbox-runtime',
    configureServer(server) {
      server.watcher.on('change', (file) => {
        if (resolve(file).startsWith(SANDBOX_DIR)) cached = null;
      });
      server.middlewares.use(SANDBOX_DOCUMENT_PATH, (_req, res) => {
        res.setHeader('Content-Type', 'text/html; charset=utf-8');
        res.setHeader('Cache-Control', 'no-store');
        res.end(buildSandboxDocument());
      });
      server.middlewares.use(SANDBOX_RUNTIME_PATH, (_req, res, next) => {
        cached ??= bundleRuntime();
        cached.then(
          (code) => {
            res.setHeader('Content-Type', 'text/javascript');
            res.setHeader('Cache-Control', 'no-store');
            res.end(code);
          },
          (e: unknown) => next(e),
        );
      });
    },
    async generateBundle() {
      this.emitFile({
        type: 'asset',
        fileName: SANDBOX_DOCUMENT_PATH.slice(1),
        source: buildSandboxDocument(),
      });
      this.emitFile({
        type: 'asset',
        fileName: SANDBOX_RUNTIME_PATH.slice(1),
        source: await bundleRuntime(),
      });
    },
  };
}
