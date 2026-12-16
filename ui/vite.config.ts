import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';
import { licenses } from './build/licenses.ts';

// https://vite.dev/config/
export default defineConfig({
  plugins: [
    svelte(),
    // `licenses.json` for the about page: the packages in the bundle and
    // the fonts in `public/fonts/` (those of the race views, then those of
    // the certificates).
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
      {
        name: 'Noto Serif Display',
        license: 'OFL-1.1',
        repository: 'https://github.com/notofonts/latin-greek-cyrillic',
        files: ['public/fonts/OFL-NotoSerifDisplay.txt'],
      },
      {
        name: 'Tangerine',
        license: 'OFL-1.1',
        repository: 'https://github.com/google/fonts/tree/main/ofl/tangerine',
        files: ['public/fonts/OFL-Tangerine.txt'],
      },
      {
        name: 'Roboto',
        license: 'OFL-1.1',
        repository: 'https://github.com/googlefonts/roboto-classic',
        files: ['public/fonts/OFL-Roboto.txt'],
      },
      {
        name: 'Roboto Condensed',
        license: 'OFL-1.1',
        repository: 'https://github.com/googlefonts/roboto-classic',
        files: ['public/fonts/OFL-Roboto.txt'],
      },
      {
        name: 'Fraunces',
        license: 'OFL-1.1',
        repository: 'https://github.com/undercasetype/Fraunces',
        files: ['public/fonts/OFL-Fraunces.txt'],
      },
      {
        name: 'Jost',
        license: 'OFL-1.1',
        repository: 'https://github.com/indestructible-type/Jost',
        files: ['public/fonts/OFL-Jost.txt'],
      },
    ]),
  ],
  build: {
    // The HEIC decoder (libheif with its WebAssembly inlined, about 2 MB)
    // is a chunk of its own, loaded only when a HEIC photo is chosen.
    chunkSizeWarningLimit: 2500,
  },
  server: {
    // In development, pass the live connection, the API and the handbook
    // on to the local service.
    proxy: {
      '/ws': { target: 'ws://127.0.0.1:8080', ws: true },
      '/api': { target: 'http://127.0.0.1:8080' },
      '/docs': { target: 'http://127.0.0.1:8080' },
    },
  },
});
