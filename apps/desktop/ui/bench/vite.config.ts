import path from 'node:path';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

// Bench server: `pnpm --filter @archa/desktop-ui bench` then open http://localhost:1421/bench/index.html?auto=1
const here = path.resolve(import.meta.dirname);
export default defineConfig({
  root: path.resolve(here, '..'),
  plugins: [react()],
  resolve: {
    alias: [{ find: /^@archa\/core$/, replacement: path.resolve(here, 'core-counted.ts') }],
  },
  server: { port: 1421, strictPort: true, fs: { allow: [path.resolve(here, '../../../..')] } },
});
