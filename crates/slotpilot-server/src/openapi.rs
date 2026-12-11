//! The OpenAPI specification (3.1) of the HTTP API, made from the code with
//! `utoipa`: each module describes its handlers with `#[utoipa::path]` and
//! the types they take and give with `ToSchema`, and hands out an
//! `OpenApiRouter` built with `routes!`, so a route and its description
//! cannot part. `serve` merges those routers into one specification, served
//! public at `GET /api/openapi.json`.
//!
//! Modules whose routes are not described yet still hand out a plain axum
//! `Router`. A test finds every route the code adds by a path of its own
//! (`.route("/api/…", …)`, which bypasses the specification) and fails
//! unless its path is in the test's list of those not described yet.

use axum::Router;
use axum::http::{HeaderValue, header};
use axum::routing::get;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;

/// Where the specification is served.
pub const SPEC_PATH: &str = "/api/openapi.json";

#[derive(OpenApi)]
#[openapi(
    info(
        title = "SlotPilot",
        description = "The HTTP API of a SlotPilot service: what its own browser UI uses, \
                       open to other programs too. Endpoints that change something need a \
                       login (the `slotpilot_session` cookie); reading public data does not."
    ),
    tags((name = "about", description = "The service, its version and its licences"))
)]
struct ApiDoc;

/// The routes of `described`, with the specification made from them at
/// `SPEC_PATH`.
pub fn serve(described: OpenApiRouter) -> Router {
    let (router, spec) = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .merge(described)
        .split_for_parts();
    let json = spec.to_json().expect("the specification turns into JSON");
    router.route(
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
        // api.rs: login, users, login settings
        "/api/me",
        "/api/setup",
        "/api/login",
        "/api/logout",
        "/api/users",
        "/api/settings",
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
        // (and their parts of "/api/settings" above)
        "/api/speech",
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
        let response = serve(crate::about_api::router())
            .oneshot(Request::get(SPEC_PATH).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&body).unwrap()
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
