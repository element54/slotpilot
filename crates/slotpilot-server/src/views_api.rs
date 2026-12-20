//! What displays need to show the race views of packages, read by anyone:
//! `GET /api/views` gives every layout that is on and usable, as
//! `GET /api/layouts/{id}` gives it (`layout_api.rs`), and every plugin
//! that is on and usable with its views, its blocks, where its files are
//! served and the values of its settings in effect (`plugin_api.rs`),
//! with the revision of the views the status carries
//! (`Status.views_revision`). A display
//! loads it at its start and again whenever that revision changes. The
//! race views built into the UI are no packages: the UI knows them.
//! `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/layouts.ts`).

use axum::Json;
use axum::extract::State;
use serde::Serialize;
use slotpilot_store::ExtensionKind;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode};
use crate::app::App;
use crate::layout_api::{DetailDto, detail_dto, states};
use crate::plugin_api::{ViewPluginDto, view_plugin};

#[derive(Clone)]
pub struct ViewsState {
    /// The layouts and plugins (the app's extension packages), whether
    /// each is on, the plugins' settings and the revision of the views.
    pub app: App,
}

pub fn router(state: ViewsState) -> OpenApiRouter {
    routes().with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<ViewsState> {
    OpenApiRouter::new().routes(routes!(views))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// The race views of packages a display can show.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ViewPackages)]
struct ViewsDto {
    /// The revision of the views when they were read, as
    /// `status.views_revision` carries it: when that differs from this,
    /// read them again.
    revision: u64,
    /// The layouts that are on and have no problem, sorted by id
    /// (`<package>/<part>`), each as `GET /api/layouts/{package}/{part}`
    /// gives it.
    layouts: Vec<DetailDto>,
    /// The plugins that run (on, their package's plugins approved) and have
    /// no problem, sorted by id (`<package>/<part>`). The values of their
    /// settings are given to every display: plugins of this version have
    /// no secret settings.
    plugins: Vec<ViewPluginDto>,
}

/// The race views of packages
///
/// What a display needs to show the race views of packages besides those
/// built into the UI: every layout that is on and has no problem, sorted
/// by id, as `GET /api/layouts/{package}/{part}` gives it; every plugin
/// that runs (it is on and its package's plugins are approved) and has no
/// problem, sorted by id, with its views and blocks, where its package's
/// files are served (`base`, by the checksum of the package) and the
/// values of its settings in effect; and the revision of the views. A
/// display reads it at its start and again whenever
/// `status.views_revision` differs from `revision`. A layout or plugin
/// that is off, not approved or has a problem is not given: a link to one
/// of its views is one to a view that is not there.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/views",
    tag = "views",
    operation_id = "getViewPackages",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The race views of packages", body = ViewsDto))
)]
async fn views(State(state): State<ViewsState>) -> ApiResult<Json<ViewsDto>> {
    tokio::task::spawn_blocking(move || {
        // Read before the layouts, so a change while they are read gives a
        // revision that differs from the status' afterwards.
        let revision = state.app.views_revision();
        let layouts = state.app.extensions().layouts().map_err(internal)?;
        let states = states(&state.app)?;
        let layouts = layouts
            .iter()
            .filter(|entry| states.is_enabled(&entry.id, ExtensionKind::Layout))
            .filter_map(|entry| detail_dto(entry, &states))
            .collect();
        let plugins = state.app.extensions().plugins().map_err(internal)?;
        let plugins = plugins
            .iter()
            .filter(|entry| states.plugin_runs(&entry.id))
            .filter_map(|entry| view_plugin(entry, &states))
            .collect();
        Ok(Json(ViewsDto {
            revision,
            layouts,
            plugins,
        }))
    })
    .await
    .unwrap_or_else(|error| Err(internal(error)))
}
