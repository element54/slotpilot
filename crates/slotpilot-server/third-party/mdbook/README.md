# Licences of the files mdBook puts into the handbook

The service carries the user handbook (`docs/user`, built with mdBook), and
mdBook copies files of its own and of other projects into every book it
builds: its theme (MPL-2.0), highlight.js, elasticlunr, mark.js, clipboard.js,
Font Awesome Free icons inlined as SVG, an Octicons icon in its CSS, and the
fonts Open Sans and Source Code Pro. `packages.json` lists them for the
mdBook version the packages are built with (the entry `mdbook`), each
with its version, licence, repository and the licence files here:

- `mdbook-LICENSE.txt`: mdBook's `LICENSE` at the tag of its version.
- `highlight.js-LICENSE.txt`, `elasticlunr-LICENSE.txt`, `mark.js-LICENSE.txt`:
  each project's `LICENSE` at the tag of the version mdBook bundles (named in
  the header of each bundled file).
- `clipboard.js-LICENSE.txt`: clipboard.js 2.0.4 says “MIT License © Zeno
  Rocha” in its README and has no licence file; this is the `LICENSE` the
  project added later (commit `ce79f170aa`).
- `fontawesome-free-LICENSE.txt`: Font Awesome's `LICENSE.txt` at tag 6.2.0;
  `fontawesome-free-CC-BY-4.0.txt` the licence of its icons, from
  https://creativecommons.org/licenses/by/4.0/legalcode.txt. Each page also
  carries the icons' attribution comment as mdBook writes it.
- `octicons-LICENSE.txt`: Octicons' `LICENSE.txt` at tag v2.0.0 (the version
  named in mdBook's `css/chrome.css`), which names the MIT License without
  its text, followed by that text from the SPDX License List.
- `open-sans-LICENSE.txt`, `source-code-pro-LICENSE.txt`: the licence files
  mdBook ships beside the fonts (`fonts/`), unchanged.

Three highlighting themes of mdBook carry no licence of their own but name
the colour schemes they come from; the `mdbook` entry carries those
projects' licences (all MIT), taken from their repositories:

- `css/tomorrow-night.css` came unchanged from highlight.js's
  `styles/tomorrow-night.css` (BSD-3-Clause, above), which credits jmblog's
  color-themes-for-highlightjs (`color-themes-for-highlightjs-LICENSE.txt`)
  and the Tomorrow theme (`tomorrow-theme-LICENSE.txt`).
- `css/highlight.css` began as highlight.js's Atelier Dune Light and was
  rewritten in mdBook since; it credits the Atelier schemes by Bram de Haan
  (`atelier-schemes-LICENSE.txt`: the licence section of that project's
  README, which names the MIT License, followed by its text from the SPDX
  License List) and Base16 (`base16-LICENSE.txt`).
- `css/ayu-highlight.css` was written for mdBook after the Ayu theme
  (`ayu-LICENSE.txt`).

The server's `build.rs` adds every entry to the third-party licences
(`GET /api/about/licenses`) and writes the files to `OUT_DIR/third-party/`
with the prefix `handbook-`, from where `packaging/build.sh` copies them into
the packages. `packaging/check-mdbook.sh` stops when the `mdbook` that builds
the book is of another version than the entry `mdbook`: after an update,
check which files the new version copies into the book (and the versions in
their headers), renew the files here and `packages.json`, then raise both
together (the workflows install mdBook with `tool: mdbook@<version>`).
