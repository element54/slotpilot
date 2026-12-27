// Swagger UI's set-up in the online handbook's api/ folder (put there by
// packaging/pages.sh): the same settings as the service's own page at
// /api/docs (crates/slotpilot-server/src/openapi.rs), with the
// specification of that version, openapi.json, beside it.
window.onload = function () {
  window.ui = SwaggerUIBundle({
    url: 'openapi.json',
    dom_id: '#swagger-ui',
    deepLinking: true,
    layout: 'StandaloneLayout',
    validatorUrl: 'none',
    showExtensions: true,
    filter: true,
    presets: [SwaggerUIBundle.presets.apis, SwaggerUIStandalonePreset],
    plugins: [SwaggerUIBundle.plugins.DownloadUrl],
  });
};
