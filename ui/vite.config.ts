import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';
import { licenses } from './build/licenses.ts';

// https://vite.dev/config/
export default defineConfig({
  plugins: [
    svelte(),
    // `licenses.json` for the about page: the packages in the bundle and
    // the fonts in `public/fonts/`.
    licenses([
      {
        name: 'Inter',
        license: 'OFL-1.1',
        repository: 'https://github.com/rsms/inter',
        files: ['public/fonts/OFL-Inter.txt'],
      },
      {
        name: 'JetBrains Mono',
        license: 'OFL-1.1',
        repository: 'https://github.com/JetBrains/JetBrainsMono',
        files: ['public/fonts/OFL-JetBrainsMono.txt'],
      },
    ]),
  ],
  build: {
    // The HEIC decoder (libheif with its WebAssembly inlined, about 2 MB)
    // is a chunk of its own, loaded only when a HEIC photo is chosen.
    chunkSizeWarningLimit: 2500,
  },
  server: {
    // In development, pass the live connection and the API on to the
    // local service.
    proxy: {
      '/ws': { target: 'ws://127.0.0.1:8080', ws: true },
      '/api': { target: 'http://127.0.0.1:8080' },
    },
  },
});
