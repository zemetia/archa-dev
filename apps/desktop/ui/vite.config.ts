import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import { sandboxRuntimePlugin } from './vite/sandboxRuntimePlugin';

// The port must match `devUrl` in ../tauri.conf.json.
export default defineConfig({
  plugins: [react(), tailwindcss(), sandboxRuntimePlugin()],
  resolve: {
    // JSON the Rust side also reads (camera presets, scene rules): one copy, no drift.
    alias: {
      '@video-data': fileURLToPath(
        new URL('../../../crates/common/archa-video/data', import.meta.url),
      ),
    },
  },
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  envPrefix: ['VITE_', 'TAURI_ENV_*'],
  build: { target: 'es2022', sourcemap: true },
});
