//! What serving built static files shares, for the browser UI (`ui.rs`)
//! and the handbook (`docs.rs`): where the files come from (a folder named
//! by an environment variable, the files embedded in the binary, or none),
//! and answering with an embedded file, its type, ETag and caching.

use std::path::PathBuf;

use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

use crate::bytes::hex;

/// Where built files come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A folder on disk.
    Dir(PathBuf),
    /// The files built into the binary.
    Embedded,
    /// Neither: pages explain how to build them.
    Missing,
}

/// Chooses the files: the folder `override_dir` (from an environment
/// variable) if set, else the embedded files if `embedded` says they are
/// there.
pub fn choose(override_dir: Option<PathBuf>, embedded: bool) -> Source {
    match override_dir {
        Some(dir) => Source::Dir(dir),
        None if embedded => Source::Embedded,
        None => Source::Missing,
    }
}

/// Whether `E` holds something to serve, i.e. an `index.html`.
pub fn has_index<E: RustEmbed>() -> bool {
    E::get("index.html").is_some()
}

impl Source {
    /// Where the files come from, for the start-up message; `build` says
    /// how to build them when there are none.
    pub fn describe(&self, build: &str) -> String {
        match self {
            Source::Dir(dir) => format!("folder {}", dir.display()),
            Source::Embedded => "built in".to_owned(),
            Source::Missing => format!("none (build it with `{build}`)"),
        }
    }
}

/// The answer when the files are missing: `text`, which says how to get
/// them, as plain text.
pub fn missing(text: &'static str) -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/plain; charset=utf-8"),
        )],
        text,
    )
        .into_response()
}

/// Whether `path`, relative to the root of the files, stays inside it:
/// no empty, `.` or `..` part, no backslash, colon or NUL that a file
/// system might read as a separator, drive or end.
pub fn is_inside(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', ':', '\0'])
    })
}

/// The file `path` of `E` (relative, without a leading slash) with its
/// type, its ETag and `cache` as `Cache-Control`; not modified if
/// `headers` ask with that ETag. `None` if there is no such file.
pub fn embedded_file<E: RustEmbed>(
    path: &str,
    headers: &HeaderMap,
    cache: &'static str,
) -> Option<Response> {
    if !is_inside(path) {
        return None;
    }
    let file = E::get(path)?;
    let etag = format!("\"{}\"", hex(&file.metadata.sha256_hash()));
    let mut response = if headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|value| value.as_bytes() == etag.as_bytes())
    {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let mut response = file.data.into_owned().into_response();
        if let Ok(value) = HeaderValue::from_str(file.metadata.mimetype()) {
            response.headers_mut().insert(header::CONTENT_TYPE, value);
        }
        response
    };
    let response_headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(&etag) {
        response_headers.insert(header::ETAG, value);
    }
    response_headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    Some(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(RustEmbed)]
    #[folder = "test-ui"]
    struct TestUi;

    #[derive(RustEmbed)]
    #[folder = "test-ui-missing"]
    #[allow_missing = true]
    struct NoUi;

    #[test]
    fn the_folder_override_wins_over_the_embedded_files() {
        assert_eq!(
            choose(Some("my/ui".into()), true),
            Source::Dir("my/ui".into())
        );
        assert_eq!(
            choose(Some("my/ui".into()), false),
            Source::Dir("my/ui".into())
        );
        assert_eq!(choose(None, true), Source::Embedded);
        assert_eq!(choose(None, false), Source::Missing);
    }

    #[test]
    fn embedded_files_need_an_index_page() {
        assert!(has_index::<TestUi>());
        assert!(!has_index::<NoUi>());
    }

    #[test]
    fn paths_must_stay_inside_the_files() {
        assert!(is_inside("index.html"));
        assert!(is_inside("assets/app-1a2b.js"));
        assert!(is_inside("..dots-in-a-name.js"));
        for path in [
            "",
            "/etc/passwd",
            "../Cargo.toml",
            "assets/../../Cargo.toml",
            "assets/./app.js",
            "assets//app.js",
            "assets/",
            "..\\Cargo.toml",
            "C:/Windows/win.ini",
            "index.html\0",
        ] {
            assert!(!is_inside(path), "{path:?}");
        }
    }

    #[test]
    fn a_path_outside_is_no_embedded_file() {
        let headers = HeaderMap::new();
        assert!(embedded_file::<TestUi>("index.html", &headers, "no-cache").is_some());
        assert!(embedded_file::<TestUi>("../test-ui/index.html", &headers, "no-cache").is_none());
        assert!(embedded_file::<TestUi>("../Cargo.toml", &headers, "no-cache").is_none());
    }
}
