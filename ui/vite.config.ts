import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

// https://vite.dev/config/
export default defineConfig({
  plugins: [svelte()],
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
})
