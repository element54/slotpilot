//! The OpenAPI specification (3.1) of the HTTP API, made from the code with
//! `utoipa`: each module describes its handlers with `#[utoipa::path]` and
//! the types they take and give with `ToSchema`, and hands out an
//! `OpenApiRouter` built with `routes!`, so a route and its description
//! cannot part. `serve` merges those routers into one specification, served
//! public at `GET /api/openapi.json`, and serves Swagger UI for it at
//! `/api/docs`: its files are built into the binary (`utoipa-swagger-ui`
//! with `vendored`, so building needs no download), and the online
//! validator is off, so the page loads nothing from the internet.
//!
//! Modules whose routes are not described yet still hand out a plain axum
//! `Router`. A test finds every route the code adds by a path of its own
//! (`.route("/api/…", …)`, which bypasses the specification) and fails
//! unless its path is in the test's list of those not described yet.

use axum::Router;
use axum::http::{HeaderValue, header};
use axum::routing::get;
use utoipa::{IntoResponses, OpenApi};
use utoipa_axum::router::OpenApiRouter;
use utoipa_swagger_ui::{Config, SwaggerUi};

/// Where the specification is served.
pub const SPEC_PATH: &str = "/api/openapi.json";

/// Where Swagger UI is served.
pub const DOCS_PATH: &str = "/api/docs";

#[derive(OpenApi)]
#[openapi(
    info(
        title = "SlotPilot",
        description = "The HTTP API of a SlotPilot service: what its own browser UI uses, \
                       open to other programs too. Endpoints that change something need a \
                       login (the `slotpilot_session` cookie); reading public data does not."
    ),
    tags(
        (name = "about", description = "The service, its version and its licences"),
        (name = "auth", description = "Setting up the first administrator, logging in and out, \
                                       one's own password"),
        (name = "users", description = "User accounts and their roles"),
        (name = "settings", description = "Settings of the service: logins, the browser \
                                           opened at the start, speech output"),
    )
)]
struct ApiDoc;

/// What an endpoint that needs a login may answer besides its own answers.
#[derive(IntoResponses)]
#[allow(dead_code)]
pub(crate) enum NeedsLogin {
    /// No valid login (`unauthorized`).
    #[response(status = 401)]
    Unauthorized,
    /// The login's role may not do this, or the request came from a page of
    /// another site (`forbidden`).
    #[response(status = 403)]
    Forbidden,
}

/// What an endpoint that changes something without a login may answer
/// besides its own answers.
#[derive(IntoResponses)]
#[allow(dead_code)]
pub(crate) enum OtherSite {
    /// The request came from a page of another site (`forbidden`).
    #[response(status = 403)]
    Forbidden,
}

/// The routes of `described`, with the specification made from them at
/// `SPEC_PATH` and Swagger UI for it at `DOCS_PATH`.
pub fn serve(described: OpenApiRouter) -> Router {
    let (router, spec) = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .merge(described)
        .split_for_parts();
    let json = finish(spec).to_string();
    let docs = SwaggerUi::new(DOCS_PATH).config(Config::new([SPEC_PATH]).validator_url("none"));
    router.merge(docs).route(
        SPEC_PATH,
        get(move || {
            let json = json.clone();
            async move {
                (
                    [(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("application/json"),
                    )],
                    json,
                )
            }
        }),
    )
}

/// The specification as JSON, as it is served.
fn finish(spec: utoipa::openapi::OpenApi) -> serde_json::Value {
    serde_json::to_value(&spec).expect("the specification turns into JSON")
}

/// The specification of every described module, made without the states
/// the routes need; `main` serves the same routes.
#[cfg(test)]
pub fn specification() -> serde_json::Value {
    let mut spec = ApiDoc::openapi();
    for module in [
        crate::about_api::router().into_openapi(),
        crate::api::routes().into_openapi(),
    ] {
        spec.merge(module);
    }
    finish(spec)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use axum::body::{Body, to_bytes};
    use axum::extract::Request;
    use axum::http::StatusCode;
    use serde_json::Value;
    use tower::ServiceExt;

    use super::*;

    /// Routes not described in the specification yet, by path prefix (a
    /// path is covered if it equals one or lies below it), grouped by the
    /// modules that serve them. A module leaves this list once its routes
    /// are described; in the end it is empty.
    const NOT_DESCRIBED_YET: &[&str] = &[
        // result_api.rs, run_api.rs
        "/api/results",
        "/api/records",
        "/api/run",
        // roster_api.rs
        "/api/drivers",
        "/api/cars",
        "/api/teams",
        // profile_api.rs
        "/api/tracks",
        "/api/races",
        // preset_api.rs, qr.rs
        "/api/presets",
        "/api/qr",
        // speech_api.rs, speech_settings_api.rs, voice_api.rs, browser.rs
        "/api/speech",
        "/api/settings/speech",
        "/api/settings/browser",
        // diag_api.rs, backup_api.rs
        "/api/diagnostics",
        "/api/backup",
    ];

    /// Routes that are no part of the HTTP API: the WebSocket, whose
    /// messages are no REST endpoints.
    const NOT_IN_THE_API: &[&str] = &["/ws"];

    fn covered(path: &str, prefixes: &[&str]) -> bool {
        prefixes.iter().any(|prefix| {
            path == *prefix
                || path
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    }

    /// The paths given as string literals to `.route(`, `.route_service(`,
    /// `.nest(` and `.nest_service(` in `source`, outside comments and
    /// before its tests.
    fn literal_routes(source: &str) -> Vec<String> {
        let code: String = source
            .split("#[cfg(test)]\nmod tests")
            .next()
            .unwrap_or_default()
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .flat_map(|line| [line, "\n"])
            .collect();
        let mut paths = Vec::new();
        for call in [".route(", ".route_service(", ".nest(", ".nest_service("] {
            for (at, _) in code.match_indices(call) {
                let rest = code[at + call.len()..].trim_start();
                if let Some(literal) = rest.strip_prefix('"')
                    && let Some(end) = literal.find('"')
                {
                    paths.push(literal[..end].to_owned());
                }
            }
        }
        paths
    }

    /// Every route the service's code adds by a path of its own, which
    /// bypasses the specification: `(file, path)`.
    fn plain_routes() -> Vec<(String, String)> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut routes = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            for route in literal_routes(&source) {
                routes.push((file.clone(), route));
            }
        }
        routes
    }

    async fn spec() -> Value {
        let auth = crate::auth::Auth::new(slotpilot_store::Database::open_in_memory().unwrap());
        let described = crate::about_api::router().merge(crate::api::router(auth));
        let response = serve(described)
            .oneshot(Request::get(SPEC_PATH).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    /// The service's HTTP side as `main` builds it: the described routes,
    /// the UI with its fallback for pages, all compressed.
    fn service(ui: &Path) -> Router {
        crate::compression::compressed(
            serve(crate::about_api::router())
                .merge(crate::ui::UiSource::Dir(ui.to_owned()).router::<crate::ui::BuiltUi>()),
        )
    }

    async fn fetch(router: Router, path: &str, gzip: bool) -> axum::response::Response {
        let mut request = Request::get(path);
        if gzip {
            request = request.header(header::ACCEPT_ENCODING, "gzip");
        }
        router
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    async fn text(response: axum::response::Response) -> String {
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(body.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn swagger_ui_shows_the_specification_offline() {
        let ui = tempfile::tempdir().unwrap();
        std::fs::write(ui.path().join("index.html"), "<title>SlotPilot</title>").unwrap();

        let redirect = fetch(service(ui.path()), DOCS_PATH, false).await;
        assert!(redirect.status().is_redirection());
        assert_eq!(redirect.headers()[header::LOCATION], "/api/docs/");

        let page = fetch(service(ui.path()), "/api/docs/", false).await;
        assert_eq!(page.status(), StatusCode::OK);
        assert!(
            page.headers()[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/html")
        );
        let page = text(page).await;
        assert!(page.contains("swagger-ui"), "{page}");
        assert!(!page.contains("<title>SlotPilot</title>"));

        let init = fetch(
            service(ui.path()),
            "/api/docs/swagger-initializer.js",
            false,
        )
        .await;
        assert_eq!(init.status(), StatusCode::OK);
        let init = text(init).await;
        assert!(init.contains(&format!("\"{SPEC_PATH}\"")), "{init}");
        // No online validator: the page loads nothing from the internet.
        assert!(init.contains("\"validatorUrl\": \"none\""), "{init}");

        let missing = fetch(service(ui.path()), "/api/docs/nothing.js", false).await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn swagger_ui_and_the_specification_are_compressed() {
        let ui = tempfile::tempdir().unwrap();
        for path in ["/api/docs/swagger-ui-bundle.js", SPEC_PATH] {
            let response = fetch(service(ui.path()), path, true).await;
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert_eq!(
                response.headers()[header::CONTENT_ENCODING],
                "gzip",
                "{path}"
            );
        }
    }

    #[test]
    fn finds_routes_given_by_literal_paths() {
        let source = "Router::new()\n    .route(\"/api/a\", get(a))\n    .route(\n        \"/api/b/{id}\",\n        put(b),\n    )\n    .nest_service(\"/api/c\", c)\n    .route(PATH, get(d));\n// .route(\"/api/doc\", get(e))\n#[cfg(test)]\nmod tests {\n    fn t() { Router::new().route(\"/api/t\", get(t)); }\n}\n";
        assert_eq!(literal_routes(source), ["/api/a", "/api/b/{id}", "/api/c"]);
    }

    #[tokio::test]
    async fn serves_the_specification_of_the_service() {
        let spec = spec().await;
        assert!(spec["openapi"].as_str().unwrap().starts_with("3.1"));
        assert_eq!(spec["info"]["title"], "SlotPilot");
        assert_eq!(spec["info"]["version"], env!("CARGO_PKG_VERSION"));
        assert!(spec["paths"]["/api/about"]["get"].is_object());
        assert!(spec["paths"]["/api/about/licenses"]["get"].is_object());
        assert!(spec["components"]["schemas"]["About"].is_object());
        assert!(spec["components"]["schemas"]["Licenses"].is_object());
    }

    /// Every `$ref` in `value`, with where it is.
    fn refs<'a>(value: &'a Value, at: String, found: &mut Vec<(String, &'a str)>) {
        match value {
            Value::Object(map) => {
                for (key, inner) in map {
                    if key == "$ref"
                        && let Some(target) = inner.as_str()
                    {
                        found.push((at.clone(), target));
                    } else {
                        refs(inner, format!("{at}/{key}"), found);
                    }
                }
            }
            Value::Array(items) => {
                for (index, inner) in items.iter().enumerate() {
                    refs(inner, format!("{at}/{index}"), found);
                }
            }
            _ => {}
        }
    }

    /// Every operation of the specification: `(method, path, operation)`.
    fn operations(spec: &Value) -> Vec<(String, String, &Value)> {
        let mut found = Vec::new();
        for (path, item) in spec["paths"].as_object().unwrap() {
            for (method, operation) in item.as_object().unwrap() {
                found.push((method.clone(), path.clone(), operation));
            }
        }
        found
    }

    #[test]
    fn the_specification_is_valid() {
        let spec = specification();
        // It reads back as an OpenAPI document.
        let parsed: utoipa::openapi::OpenApi = serde_json::from_value(spec.clone()).unwrap();
        assert!(!parsed.paths.paths.is_empty());

        // Every reference points into the document, to something there.
        let mut found = Vec::new();
        refs(&spec, String::new(), &mut found);
        assert!(!found.is_empty());
        for (at, target) in found {
            let pointer = target
                .strip_prefix('#')
                .unwrap_or_else(|| panic!("{at}: {target} points outside the document"));
            assert!(
                spec.pointer(pointer).is_some(),
                "{at}: {target} points to nothing"
            );
        }

        // Every operation has an id of its own, one tag that is described,
        // and says which role it needs.
        let tags: Vec<&str> = spec["tags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tag| tag["name"].as_str().unwrap())
            .collect();
        let mut ids = std::collections::BTreeSet::new();
        for (method, path, operation) in operations(&spec) {
            let id = operation["operationId"]
                .as_str()
                .unwrap_or_else(|| panic!("{method} {path} has no operationId"));
            assert!(ids.insert(id), "{method} {path}: operationId {id} twice");
            let first = id.chars().next().unwrap();
            assert!(
                first.is_ascii_lowercase() && id.chars().all(|c| c.is_ascii_alphanumeric()),
                "{method} {path}: operationId {id} is not camelCase"
            );
            let operation_tags = operation["tags"].as_array().unwrap();
            assert_eq!(operation_tags.len(), 1, "{method} {path}");
            assert!(
                tags.contains(&operation_tags[0].as_str().unwrap()),
                "{method} {path}: tag {} not described",
                operation_tags[0]
            );
            assert!(
                operation["summary"].is_string(),
                "{method} {path} has no summary"
            );
            let description = operation["description"].as_str().unwrap_or_default();
            assert!(
                [
                    "Role: none.",
                    "Role: any login.",
                    "Role: race control.",
                    "Role: administrator."
                ]
                .iter()
                .any(|role| description.contains(role)),
                "{method} {path} does not say which role it needs: {description:?}"
            );
        }
    }

    #[test]
    fn every_route_is_described_or_listed_as_not_yet() {
        let routes = plain_routes();
        let mut bypassing = Vec::new();
        for (file, path) in &routes {
            if !covered(path, NOT_DESCRIBED_YET) && !covered(path, NOT_IN_THE_API) {
                bypassing.push(format!("{file}: {path}"));
            }
        }
        assert!(
            bypassing.is_empty(),
            "routes missing from the specification; describe them with \
             #[utoipa::path] and add them with routes!: {bypassing:?}"
        );

        for prefix in NOT_DESCRIBED_YET {
            assert!(
                routes.iter().any(|(_, path)| covered(path, &[prefix])),
                "no route left below {prefix}: take it off NOT_DESCRIBED_YET"
            );
        }
    }
}
