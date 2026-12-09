//! What the about page shows, public: `GET /api/about` (the service's
//! version, the commit it was built from and where its source lives) and
//! `GET /api/about/licenses` (every crate the service is linked with and its
//! licence texts, collected by `build.rs` when the service was built).

use axum::http::{HeaderValue, header};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

/// The commit the service was built from; empty if unknown.
const COMMIT: &str = include_str!(concat!(env!("OUT_DIR"), "/commit.txt"));

/// The crates the service is linked with and their licences, as JSON:
/// `{packages: [{name, version, license, repository, files: [{name, text}]}],
/// texts: [...]}`, where a file's `text` is its index in `texts`.
const LICENSES: &str = include_str!(concat!(env!("OUT_DIR"), "/licenses.json"));

pub fn router() -> Router {
    Router::new()
        .route("/api/about", get(about))
        .route("/api/about/licenses", get(licenses))
}

#[derive(Debug, Serialize, PartialEq)]
pub struct About {
    pub version: &'static str,
    pub commit: Option<&'static str>,
    pub repository: &'static str,
}

pub fn about_info() -> About {
    About {
        version: env!("CARGO_PKG_VERSION"),
        commit: Some(COMMIT.trim()).filter(|commit| !commit.is_empty()),
        repository: env!("CARGO_PKG_REPOSITORY"),
    }
}

async fn about() -> Json<About> {
    Json(about_info())
}

async fn licenses() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )],
        LICENSES,
    )
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::extract::Request;
    use axum::http::StatusCode;
    use serde_json::Value;
    use tower::ServiceExt;

    use super::*;

    async fn get_json(path: &str) -> Value {
        let response = router()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    #[tokio::test]
    async fn tells_the_version_and_the_repository() {
        let about = get_json("/api/about").await;
        assert_eq!(about["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(
            about["repository"],
            "https://github.com/element54/slotpilot"
        );
        assert!(about["commit"].is_null() || about["commit"].is_string());
    }

    #[tokio::test]
    async fn lists_the_linked_crates_with_their_licences() {
        let licenses = get_json("/api/about/licenses").await;
        let packages = licenses["packages"].as_array().unwrap();
        let texts = licenses["texts"].as_array().unwrap();
        let named = |name: &str| packages.iter().find(|package| package["name"] == name);

        let axum = named("axum").expect("axum is listed");
        assert!(axum["license"].as_str().unwrap().contains("MIT"));
        let files = axum["files"].as_array().unwrap();
        assert!(!files.is_empty());
        for file in files {
            let text = file["text"].as_u64().unwrap() as usize;
            assert!(texts[text].as_str().unwrap().contains("Permission"));
        }
        // Crates of the other SlotPilot crates too, but not those crates.
        assert!(named("rusqlite").is_some());
        assert!(named("slotpilot-core").is_none());
        for package in packages {
            assert!(package["license"].is_string(), "{package}");
        }
    }
}
