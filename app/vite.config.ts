import react from '@vitejs/plugin-react';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vitest/config';

const tunnel = fileURLToPath(new URL('../tunnel/src/index.ts', import.meta.url));

// the timing report of a slow machine is not a warning about the page
const quiet = { bundlerTimings: false, pluginTimings: false };

export default defineConfig({
  base: './',
  plugins: [react()],
  resolve: { alias: { tunnel } },
  worker: { format: 'es', rolldownOptions: { checks: quiet } },
  build: { target: 'es2023', chunkSizeWarningLimit: 2500, rolldownOptions: { checks: quiet } },
  server: { fs: { allow: ['..'] } },
  test: { environment: 'node', include: ['src/**/*.test.ts'] },
});
