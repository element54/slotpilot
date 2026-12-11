# Notices of the libraries bundled in Swagger UI

The service carries Swagger UI for its API docs (`utoipa-swagger-ui` with the
`vendored` feature). Its JavaScript bundles contain third-party libraries
whose notices the source archive the crate builds with leaves out. They are
taken unchanged from the npm package `swagger-ui-dist` of the same version,
which is in `VERSION`:

- `swagger-ui-bundle.js.LICENSE.txt`: the notices of `swagger-ui-bundle.js`
  (`swagger-ui-es-bundle.js` has the same, `swagger-ui-es-bundle-core.js`
  some of them)
- `swagger-ui-standalone-preset.js.LICENSE.txt`: the notices of
  `swagger-ui-standalone-preset.js`

The server's `build.rs` adds them to the `swagger-ui` entry of the
third-party licences (`GET /api/about/licenses`) and to the files the release
archives carry in `third-party/`. It stops the build when the Swagger UI it
embeds is of another version than `VERSION`: after an update, take both files
from `swagger-ui-dist` of the new version and change `VERSION`.
