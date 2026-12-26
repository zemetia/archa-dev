import path from 'node:path';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

// Production-mode bench bundle (no React dev runtime): `vite build -c bench/vite.build.config.ts`,
// then `vite preview -c bench/vite.build.config.ts`. OUT overrides the output dir (keep it off a small drive).
const here = path.resolve(import.meta.dirname);
export default defineConfig({
  root: path.resolve(here, '..'),
  plugins: [react()],
  resolve: { alias: [{ find: /^@archa\/core$/, replacement: path.resolve(here, 'core-counted.ts') }] },
  build: {
    outDir: process.env.OUT ?? path.resolve(here, '../dist-bench'),
    emptyOutDir: true,
    minify: false,
    rollupOptions: { input: path.resolve(here, 'index.html') },
  },
  preview: { port: 1421, strictPort: true },
});
