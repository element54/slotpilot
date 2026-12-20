import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';
import { licenses, type LicensePolicy } from './build/licenses.ts';

// What the packages in the bundle may be licensed under: all of it can be
// shipped with SlotPilot under MIT, the same list as deny.toml has for the
// crates. Of a package licensed under a choice (`MIT OR Apache-2.0`), any
// one allowed here is enough. The build fails on a package with another
// licence, or without a licence file.
const licensePolicy: LicensePolicy = {
  allow: [
    'Apache-2.0',
    'Apache-2.0 WITH LLVM-exception',
    'BSD-2-Clause',
    'BSD-3-Clause',
    'BSL-1.0',
    'CC0-1.0',
    'CDLA-Permissive-2.0',
    'ISC',
    'MIT',
    'MIT-0',
    'Unicode-3.0',
    'Unlicense',
    'Zlib',
  ],
  // Only the packages named, as deny.toml's exceptions.
  exceptions: {
    // The HEIC decoder (libheif with libde265), to read HEIC photos in the
    // browser. Used unmodified, as a separate library: a chunk of its own,
    // loaded only when a HEIC photo is chosen. Its licence ships with it
    // (`files` below, the about page, `third-party/` of every package).
    'libheif-js': ['LGPL-3.0'],
  },
  // Licence files below a package's top folder that ship too.
  files: {
    // libheif's own: the LGPL with the GNU GPL it builds on, which the LGPL
    // asks to be given along; the package's top holds the LGPL alone.
    'libheif-js': ['libheif/LICENSE'],
  },
};

// https://vite.dev/config/
export default defineConfig({
  plugins: [
    svelte(),
    // `licenses.json` for the about page: the packages in the bundle and
    // the fonts in `public/fonts/` (those of the race views, then those of
    // the certificates), with the policy above.
    licenses(
      [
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
      ],
      licensePolicy,
    ),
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
