//! What the about page shows, public: `GET /api/about` (the service's
//! version, the commit it was built from and where its source lives) and
//! `GET /api/about/licenses` (every crate the service and the tray are linked with and its
//! licence texts, collected by `build.rs` when the service was built).

use axum::Json;
use axum::http::{HeaderValue, header};
use axum::response::IntoResponse;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

/// The commit the service was built from; empty if unknown.
const COMMIT: &str = include_str!(concat!(env!("OUT_DIR"), "/commit.txt"));

/// The crates the service and the tray are linked with and their licences, as JSON:
/// `{packages: [{name, version, license, repository, files: [{name, text}]}],
/// texts: [...]}`, where a file's `text` is its index in `texts`.
const LICENSES: &str = include_str!(concat!(env!("OUT_DIR"), "/licenses.json"));

pub fn router() -> OpenApiRouter {
    OpenApiRouter::new()
        .routes(routes!(about))
        .routes(routes!(licenses))
}

/// The service: its version, the commit it was built from and where its
/// source lives.
#[derive(Debug, Serialize, PartialEq, ToSchema)]
pub struct About {
    /// The version of the service (SemVer).
    #[schema(example = json!(env!("CARGO_PKG_VERSION")))]
    pub version: &'static str,
    /// The short id of the commit the service was built from, if known.
    #[schema(required = true)]
    pub commit: Option<&'static str>,
    /// Where the source code lives.
    #[schema(example = "https://github.com/element54/slotpilot")]
    pub repository: &'static str,
}

// The licences are sent as `build.rs` wrote them; these types only describe
// them in the specification (and a test reads them with these).

/// The third-party software the service and the desktop tray are linked
/// with, and the licences.
#[derive(Deserialize, ToSchema)]
#[allow(dead_code)]
pub struct Licenses {
    /// Every package, sorted by name and version.
    pub packages: Vec<LicensedPackage>,
    /// The licence texts, each once; files point into this list.
    pub texts: Vec<String>,
}

/// A third-party package and its licence.
#[derive(Deserialize, ToSchema)]
#[allow(dead_code)]
pub struct LicensedPackage {
    pub name: String,
    pub version: String,
    /// Its licence as an SPDX expression, as the package states it.
    #[schema(required = true)]
    pub license: Option<String>,
    /// Where its source lives, if it says.
    #[schema(required = true)]
    pub repository: Option<String>,
    /// Its licence and notice files.
    pub files: Vec<LicenseFile>,
}

/// A licence or notice file of a package.
#[derive(Deserialize, ToSchema)]
#[allow(dead_code)]
pub struct LicenseFile {
    /// The file's path within the package.
    pub name: String,
    /// Its text, as an index into `texts`.
    pub text: usize,
}

pub fn about_info() -> About {
    About {
        version: env!("CARGO_PKG_VERSION"),
        commit: Some(COMMIT.trim()).filter(|commit| !commit.is_empty()),
        repository: env!("CARGO_PKG_REPOSITORY"),
    }
}

/// The service's version, commit and repository
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/about",
    tag = "about",
    operation_id = "getAbout",
    extensions(("x-stability" = json!("stable"))),
    responses((status = OK, description = "About the service", body = About))
)]
async fn about() -> Json<About> {
    Json(about_info())
}

/// The third-party software in the service and its licences
///
/// The crates the service and the desktop tray are linked with, collected
/// when the service was built, Swagger UI, and what mdBook put into the
/// handbook.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/about/licenses",
    tag = "about",
    operation_id = "getLicenses",
    extensions(("x-stability" = json!("stable"))),
    responses((status = OK, description = "Third-party licences", body = Licenses))
)]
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
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::StatusCode;
    use serde_json::Value;
    use tower::ServiceExt;

    use super::*;
    use crate::test_support;

    async fn get_json(path: &str) -> Value {
        let (router, _) = router().split_for_parts();
        let response = router
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = test_support::body_bytes(response.into_body()).await;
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

    #[test]
    fn the_version_example_is_the_version() {
        let spec = crate::openapi::specification();
        assert_eq!(
            spec["components"]["schemas"]["About"]["properties"]["version"]["example"],
            env!("CARGO_PKG_VERSION")
        );
    }

    #[test]
    fn the_licences_are_as_described() {
        let licenses: Licenses = serde_json::from_str(LICENSES).unwrap();
        assert!(!licenses.packages.is_empty());
        for package in &licenses.packages {
            for file in &package.files {
                assert!(file.text < licenses.texts.len(), "{}", package.name);
            }
        }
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
        // The crates that describe the API, and Swagger UI, which comes
        // without a crate of its own.
        for name in ["utoipa", "utoipa-axum", "utoipa-swagger-ui"] {
            assert!(named(name).is_some(), "{name}");
        }
        let swagger_ui = named("swagger-ui").expect("Swagger UI is listed");
        assert_eq!(swagger_ui["license"], "Apache-2.0");
        let files = swagger_ui["files"].as_array().unwrap();
        let text = |name: &str| {
            let file = files.iter().find(|file| file["name"] == name).unwrap();
            texts[file["text"].as_u64().unwrap() as usize]
                .as_str()
                .unwrap()
        };
        assert!(text("LICENSE").contains("Apache License"));
        assert!(text("NOTICE").contains("swagger-ui"));
        // The notices of the libraries bundled in it, checked in for the
        // version embedded.
        let checked_in = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/third-party/swagger-ui/VERSION"
        );
        let version = std::fs::read_to_string(checked_in).unwrap();
        assert_eq!(swagger_ui["version"], version.trim());
        assert!(text("swagger-ui-bundle.js.LICENSE.txt").contains("DOMPurify"));
        assert!(text("swagger-ui-standalone-preset.js.LICENSE.txt").contains("ieee754"));
        assert!(text("swagger-ui-js-yaml.LICENSE.txt").contains("Vitaly Puzrin"));
        // What mdBook put into the handbook, as checked in.
        let handbook: Vec<Value> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/third-party/mdbook/packages.json"
        )))
        .unwrap();
        for part in &handbook {
            let listed = named(part["name"].as_str().unwrap()).expect("listed");
            assert_eq!(listed["version"], part["version"]);
            assert_eq!(listed["license"], part["license"]);
            assert_eq!(
                listed["files"].as_array().unwrap().len(),
                part["files"].as_array().unwrap().len()
            );
        }
        let mdbook = named("mdbook").expect("mdBook is listed");
        assert_eq!(mdbook["license"], "MPL-2.0");
        let highlight = named("highlight.js").expect("highlight.js is listed");
        let file = &highlight["files"][0];
        let text = texts[file["text"].as_u64().unwrap() as usize]
            .as_str()
            .unwrap();
        assert!(text.contains("BSD 3-Clause"));
        // Crates of the other SlotPilot crates too, but not those crates.
        assert!(named("rusqlite").is_some());
        assert!(named("slotpilot-core").is_none());
        // The tray's too.
        assert!(named("sys-locale").is_some());
        if cfg!(target_os = "linux") {
            assert!(named("ksni").is_some());
        }
        for package in packages {
            assert!(package["license"].is_string(), "{package}");
        }
        let without_text: Vec<&Value> = packages
            .iter()
            .filter(|package| package["files"].as_array().unwrap().is_empty())
            .map(|package| &package["name"])
            .collect();
        assert!(
            without_text.is_empty(),
            "no licence text, see third-party/crates/README.md: {without_text:?}"
        );
    }

    /// Those of the other systems too, which the list of this one lacks.
    #[test]
    fn licences_checked_in_for_crates_are_of_the_versions_used() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/third-party/crates");
        let read = |path: String| std::fs::read_to_string(&path).expect(&path);
        let lock = read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock").to_owned());
        let packages: Vec<Value> =
            serde_json::from_str(&read(format!("{folder}/packages.json"))).unwrap();
        for package in &packages {
            for (name, version) in package["crates"].as_object().unwrap() {
                let locked = format!("name = \"{name}\"\nversion = {version}\n");
                assert!(
                    lock.contains(&locked),
                    "{name} {version} is not used: see {folder}/README.md"
                );
            }
            for file in package["files"].as_array().unwrap() {
                let folder_of = package["folder"].as_str().unwrap();
                let path = format!("{folder}/{folder_of}/{}", file.as_str().unwrap());
                assert!(!read(path).trim().is_empty());
            }
        }
    }
}
