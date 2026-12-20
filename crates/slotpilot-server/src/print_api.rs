//! The HTTP API of what printouts show besides their content: the logo for
//! printouts and the logo of the chosen track profile.
//! `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/settings.ts`).
//!
//! The logo for printouts is one image for the whole installation, stored
//! as a driver's photo is, in `photos/print-logo.<ext>` (so every backup
//! holds it). `GET /api/settings/print` tells everyone where it and the
//! chosen track profile's logo are served, each with a version; `GET
//! /api/print-logo` serves it to everyone; administrators replace (`PUT`)
//! and delete it. Printouts show it at the top, else the track's logo, else
//! the light logo of the display's theme, else SlotPilot's; which track's
//! logo is the UI's choice.

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::HeaderMap;
use axum::middleware;
use axum::response::Response;
use serde::Serialize;
use slotpilot_store::photos::{PrintLogo, PrintLogos};
use slotpilot_store::{MAX_PHOTO_BYTES, Photos, Role};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{
    ApiError, ApiResult, ErrorCode, credential, large_bodies, login_check, same_origin_only,
};
use crate::app::App;
use crate::auth::Auth;
use crate::openapi::NeedsLogin;
use crate::roster::photo_version;
use crate::roster_api::{photo_body, photo_error, photo_response};

/// What the handlers need: the login check and the service state.
#[derive(Clone)]
pub struct PrintState {
    pub auth: Auth,
    pub app: App,
}

pub fn router(state: PrintState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .layer(login_check(state.auth.clone()))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<PrintState> {
    OpenApiRouter::new()
        .routes(routes!(print_settings))
        // Room for the largest image; bigger ones are refused below.
        .routes(large_bodies(
            routes!(print_logo, upload_print_logo, delete_print_logo),
            Role::Admin,
            MAX_PHOTO_BYTES + 1,
        ))
}

/// Where the logos of printouts are served.
#[derive(Debug, Serialize, ToSchema)]
struct PrintSettings {
    /// Where the logo for printouts is served, with a version that changes
    /// with every new logo; `null` without one.
    #[schema(required = true)]
    logo: Option<String>,
    /// Where the logo of the chosen track profile is served, as the
    /// snapshot's `track.logo` gives it; `null` without one.
    #[schema(required = true)]
    track_logo: Option<String>,
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

fn logos(app: &App) -> PrintLogos {
    Photos::print_logo(app.data_dir())
}

/// Where the logo for printouts is served, with its version; `None`
/// without one.
fn print_logo_url(app: &App) -> Option<String> {
    photo_version(&logos(app), PrintLogo).map(|version| format!("/api/print-logo?v={version}"))
}

fn settings_of(app: &App) -> PrintSettings {
    PrintSettings {
        logo: print_logo_url(app),
        track_logo: app.chosen_track_logo(),
    }
}

/// Runs `work` where it may block, after checking that the caller has at
/// least `role` (none: anyone).
async fn run<T: Send + 'static>(
    state: &PrintState,
    headers: &HeaderMap,
    role: Option<Role>,
    work: impl FnOnce(&App) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let state = state.clone();
    let token = credential(headers);
    let result = tokio::task::spawn_blocking(move || {
        if let Some(role) = role {
            state.auth.require_role(token.as_deref(), role)?;
        }
        work(&state.app)
    })
    .await;
    result.unwrap_or_else(|error| Err(internal(error)))
}

/// The logos of printouts
///
/// Where the logo for printouts and the logo of the chosen track profile
/// are served, each with a version, or `null`. Printouts show the logo for
/// printouts, else the track's logo, else the light logo of the display's
/// theme, else SlotPilot's; a certificate puts its design's own logo first.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/settings/print",
    tag = "settings",
    operation_id = "getPrintSettings",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "Where the logos are served", body = PrintSettings))
)]
async fn print_settings(
    State(state): State<PrintState>,
    headers: HeaderMap,
) -> ApiResult<Json<PrintSettings>> {
    run(&state, &headers, None, |app| Ok(Json(settings_of(app)))).await
}

/// The logo for printouts
///
/// For everyone, as track logos. The address `GET /api/settings/print`
/// gives carries a version, so it may be cached.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/print-logo",
    tag = "settings",
    operation_id = "getPrintLogo",
    extensions(("x-stability" = json!("experimental"))),
    params(("v" = Option<String>, Query, description = "The logo's version, as \
                                                         `GET /api/settings/print` gives it; \
                                                         ignored")),
    responses(
        (status = OK, description = "The logo; an SVG image with a `Content-Security-Policy` \
                                       that keeps it from running or loading anything",
         content(("image/jpeg"), ("image/png"), ("image/webp"), ("image/svg+xml"))),
        (status = NOT_FOUND, description = "No logo for printouts (`unknown_profile`, as for \
                                            a track profile without a logo)"),
    )
)]
async fn print_logo(State(state): State<PrintState>) -> Response {
    let logos = logos(&state.app);
    let logo = tokio::task::spawn_blocking(move || logos.read(PrintLogo)).await;
    photo_response(logo, ErrorCode::UnknownProfile)
}

/// Replace the logo for printouts
///
/// The request body is the image, as for a track profile's logo: JPEG,
/// PNG, WebP or SVG, up to 25 MiB, stored upright, without metadata and at
/// most 1024 pixels wide and high, or as SVG with only what draws.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/print-logo",
    tag = "settings",
    operation_id = "uploadPrintLogo",
    extensions(("x-stability" = json!("experimental"))),
    request_body(
        description = "The image",
        content(("image/jpeg"), ("image/png"), ("image/webp"), ("image/svg+xml"))
    ),
    responses(
        (status = OK, description = "The logos with the new one", body = PrintSettings),
        (status = BAD_REQUEST, description = "No body (`bad_request`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than 25 MiB (`photo_too_large`)"),
        (status = UNSUPPORTED_MEDIA_TYPE, description = "No JPEG, PNG, WebP or SVG image the \
                                                         service can read \
                                                         (`unsupported_photo`), or an SVG \
                                                         image it cannot make safe \
                                                         (`invalid_svg`)"),
        NeedsLogin,
    )
)]
async fn upload_print_logo(
    State(state): State<PrintState>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> ApiResult<Json<PrintSettings>> {
    let body = photo_body(body)?;
    run(&state, &headers, Some(Role::Admin), move |app| {
        logos(app).save(PrintLogo, &body).map_err(photo_error)?;
        Ok(Json(settings_of(app)))
    })
    .await
}

/// Delete the logo for printouts
///
/// Printouts then show the track's logo again, if it has one.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/print-logo",
    tag = "settings",
    operation_id = "deletePrintLogo",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The logos without it; also when there was none",
         body = PrintSettings),
        NeedsLogin,
    )
)]
async fn delete_print_logo(
    State(state): State<PrintState>,
    headers: HeaderMap,
) -> ApiResult<Json<PrintSettings>> {
    run(&state, &headers, Some(Role::Admin), |app| {
        logos(app).remove(PrintLogo).map_err(internal)?;
        Ok(Json(settings_of(app)))
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};

    use axum::Router;
    use axum::body::Body;
    use axum::http::{Method, StatusCode, header};
    use serde_json::{Value, json};
    use slotpilot_store::{Database, TrackLogo};
    use tempfile::TempDir;

    use super::*;
    use crate::app::tests::app;
    use crate::openapi::assert_matches;
    use crate::roster::tests::PNG;
    use crate::test_support::{self, Reply, assert_problem};

    const SVG: &[u8] =
        br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><circle r="4"/></svg>"#;

    struct Fixture {
        service: Router,
        app: App,
        admin: String,
        race_control: String,
        folder: TempDir,
    }

    fn fixture() -> Fixture {
        let (app, _events, folder) = app();
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
            .unwrap();
        let race_control = auth
            .login("Bert", "bert-password", IpAddr::V4(Ipv4Addr::LOCALHOST))
            .unwrap()
            .token;
        let (service, _) = router(PrintState {
            auth,
            app: app.clone(),
        })
        .split_for_parts();
        Fixture {
            service,
            app,
            admin,
            race_control,
            folder,
        }
    }

    impl Fixture {
        async fn send(
            &self,
            token: Option<&str>,
            method: Method,
            path: &str,
            body: &[u8],
        ) -> Reply {
            let request = test_support::request(method, path, token)
                .header(header::CONTENT_TYPE, "application/octet-stream")
                .body(Body::from(body.to_vec()))
                .unwrap();
            test_support::send(&self.service, request).await
        }

        async fn settings(&self) -> Value {
            let reply = self
                .send(None, Method::GET, "/api/settings/print", b"")
                .await;
            assert_eq!(reply.status, StatusCode::OK);
            let body = reply.json();
            assert_matches(schema(), &body);
            body
        }

        async fn upload(&self, body: &[u8]) -> Reply {
            self.send(Some(&self.admin), Method::PUT, "/api/print-logo", body)
                .await
        }

        /// The snapshot's `track.logo`, as race views get it.
        fn snapshot_logo(&self) -> Value {
            let snapshot: Value = serde_json::from_str(&self.app.snapshot_json()).unwrap();
            snapshot["track"]["logo"].clone()
        }
    }

    fn schema() -> Value {
        json!({"$ref": "#/components/schemas/PrintSettings"})
    }

    #[tokio::test]
    async fn a_logo_is_refused_before_its_body_is_read() {
        let f = fixture();
        test_support::assert_refused_unread(
            &f.service,
            Method::PUT,
            "/api/print-logo",
            test_support::Login::None,
            "image/png",
            ErrorCode::Unauthorized,
        )
        .await;
        test_support::assert_refused_unread(
            &f.service,
            Method::PUT,
            "/api/print-logo",
            test_support::Login::Cookie(&f.race_control),
            "image/png",
            ErrorCode::Forbidden,
        )
        .await;
    }

    #[tokio::test]
    async fn everyone_reads_that_there_is_no_logo_for_printouts_at_first() {
        let f = fixture();
        assert_eq!(
            f.settings().await,
            json!({"logo": null, "track_logo": null})
        );
        let reply = f.send(None, Method::GET, "/api/print-logo", b"").await;
        assert_problem(&reply, ErrorCode::UnknownProfile);
    }

    #[tokio::test]
    async fn only_administrators_upload_the_logo_for_printouts() {
        let f = fixture();
        let reply = f.send(None, Method::PUT, "/api/print-logo", PNG).await;
        assert_problem(&reply, ErrorCode::Unauthorized);
        let reply = f
            .send(Some(&f.race_control), Method::PUT, "/api/print-logo", PNG)
            .await;
        assert_problem(&reply, ErrorCode::Forbidden);
        let reply = f.send(None, Method::DELETE, "/api/print-logo", b"").await;
        assert_problem(&reply, ErrorCode::Unauthorized);
        let reply = f
            .send(
                Some(&f.race_control),
                Method::DELETE,
                "/api/print-logo",
                b"",
            )
            .await;
        assert_problem(&reply, ErrorCode::Forbidden);
        assert_eq!(f.settings().await["logo"], Value::Null);

        assert_problem(&f.upload(b"GIF89a").await, ErrorCode::UnsupportedPhoto);
        // Data after the end of a PNG is ignored when it is decoded.
        let mut largest = PNG.to_vec();
        largest.resize(MAX_PHOTO_BYTES + 1, 0);
        assert_problem(&f.upload(&largest).await, ErrorCode::PhotoTooLarge);
        // Beyond the body limit too.
        largest.extend_from_slice(&[0; 1024]);
        assert_problem(&f.upload(&largest).await, ErrorCode::PhotoTooLarge);
        assert_eq!(f.settings().await["logo"], Value::Null);
        assert!(!f.folder.path().join("photos").exists());
    }

    #[tokio::test]
    async fn the_logo_for_printouts_is_shown_to_everyone_replaced_and_deleted() {
        let f = fixture();
        let reply = f.upload(PNG).await;
        assert_eq!(reply.status, StatusCode::OK);
        let body = reply.json();
        assert_matches(schema(), &body);
        let logo = body["logo"].as_str().unwrap().to_owned();
        assert!(logo.starts_with("/api/print-logo?v="), "{logo}");
        assert_eq!(f.settings().await, body);
        assert!(f.folder.path().join("photos/print-logo.png").is_file());

        // Shown without a login, cacheable since its address has a version.
        let reply = f.send(None, Method::GET, &logo, b"").await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.headers[header::CONTENT_TYPE], "image/png");
        assert_eq!(reply.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(
            reply.headers[header::CACHE_CONTROL],
            "public, max-age=86400"
        );
        assert!(!reply.headers.contains_key(header::CONTENT_SECURITY_POLICY));
        assert_eq!(reply.bytes, PNG);

        // A drawing replaces it, made safe, at a new address, with a strict
        // policy.
        std::thread::sleep(std::time::Duration::from_millis(5));
        let reply = f.upload(SVG).await;
        assert_eq!(reply.status, StatusCode::OK);
        let newer = reply.json()["logo"].as_str().unwrap().to_owned();
        assert_ne!(newer, logo);
        assert!(!f.folder.path().join("photos/print-logo.png").exists());
        let reply = f.send(None, Method::GET, &newer, b"").await;
        assert_eq!(reply.headers[header::CONTENT_TYPE], "image/svg+xml");
        let policy = reply.headers[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap();
        assert!(policy.starts_with("default-src 'none'"), "{policy}");
        assert_eq!(
            String::from_utf8(reply.bytes.to_vec()).unwrap(),
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><circle r=\"4\"/></svg>\n"
        );

        let reply = f
            .send(Some(&f.admin), Method::DELETE, "/api/print-logo", b"")
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json(), json!({"logo": null, "track_logo": null}));
        let reply = f.send(None, Method::GET, "/api/print-logo", b"").await;
        assert_problem(&reply, ErrorCode::UnknownProfile);
        // Again: there is none.
        let reply = f
            .send(Some(&f.admin), Method::DELETE, "/api/print-logo", b"")
            .await;
        assert_eq!(reply.status, StatusCode::OK);
    }

    #[tokio::test]
    async fn the_track_logo_is_that_of_the_chosen_track_profile() {
        let f = fixture();
        let mut club = f.app.profile_dir().load().tracks[0].clone();
        club.id = "club".to_owned();
        club.name = "Club".to_owned();
        let club = f
            .app
            .change_profiles(|dir, _| dir.create_track(&club))
            .unwrap();
        let logos = Photos::track_logos(f.app.data_dir());
        logos.save(TrackLogo::of(&club.id).unwrap(), PNG).unwrap();
        f.app.track_logos_changed();
        assert_eq!(f.settings().await["track_logo"], Value::Null);

        let select = json!({"type": "select_track", "id": club.id}).to_string();
        f.app.handle(&select, Some(Role::Admin)).unwrap();
        let track_logo = f.settings().await["track_logo"].clone();
        let address = track_logo.as_str().unwrap();
        assert!(
            address.starts_with(&format!("/api/tracks/{}/logo?v=", club.id)),
            "{address}"
        );
        assert_eq!(track_logo, f.snapshot_logo());

        // The logo for printouts stays apart from it.
        f.upload(PNG).await;
        assert_eq!(f.settings().await["track_logo"], track_logo);
        let select = r#"{"type":"select_track","id":"standard"}"#;
        f.app.handle(select, Some(Role::Admin)).unwrap();
        let settings = f.settings().await;
        assert_eq!(settings["track_logo"], Value::Null);
        assert!(settings["logo"].is_string());
    }
}
