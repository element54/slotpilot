# Swagger UI and the notices of the libraries bundled in it

The service carries Swagger UI for its API docs (`utoipa-swagger-ui` with the
`vendored` feature), and so does the online API reference
(`packaging/pages.sh`). Both take it from here, in the version in `VERSION`.

## The crate

`utoipa-swagger-ui` takes Swagger UI's files from the crate
`utoipa-swagger-ui-vendored`. The one on crates.io, 0.2.0, carries Swagger UI
5.32.6, so this folder is a crate of the same name and version that stands in
for it (`[patch.crates-io]` in the root `Cargo.toml`):

- `res/v<version>.zip`: the source archive of the release, unchanged from
  `https://github.com/swagger-api/swagger-ui/archive/refs/tags/v<version>.zip`.
  5.36.0 has the SHA-256
  `f903f3c3bc68f0996528c129a030328f85e17a5b8802efad40b969f53571da69`.
- `src/lib.rs`: the bytes of that archive, under the name `utoipa-swagger-ui`
  expects.

Once crates.io has a version with the same or a newer Swagger UI, drop the
crate and the patch and have `packaging/pages.sh` download the crate again.

## The notices

- `swagger-ui-bundle.js.LICENSE.txt`: the notices of `swagger-ui-bundle.js`
  (`swagger-ui-es-bundle.js` has the same, `swagger-ui-es-bundle-core.js`
  some of them)
- `swagger-ui-standalone-preset.js.LICENSE.txt`: the notices of
  `swagger-ui-standalone-preset.js`
- `swagger-ui-js-yaml.LICENSE.txt`: the licence of js-yaml, which both bundle
  but do not name in their notices

The first two are taken unchanged from the npm package `swagger-ui-dist` of
the same version, the last from the npm package `js-yaml` of the version in
Swagger UI's `package.json` (4.3.2).

The server's `build.rs` adds them to the `swagger-ui` entry of the
third-party licences (`GET /api/about/licenses`) and to the files the release
archives carry in `third-party/`. It stops the build when the Swagger UI it
embeds is of another version than `VERSION`.

## Raising Swagger UI

1. Put the new release's archive into `res/` in place of the old one, and
   change its name in `src/lib.rs` and its SHA-256 above.
2. Take the notices anew and change `VERSION`.
3. Open `/api/docs` of a service built with it and try a request.
