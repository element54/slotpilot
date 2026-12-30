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
//! Every operation has one tag per area, an `operationId` in camelCase for
//! generated clients, a summary (the first line of its doc comment) and a
//! description that ends with the role it needs (`Role: none.`, `Role: any
//! login.`, `Role: race control.` or `Role: administrator.`); errors are
//! listed by status code with their codes in the description, and `finish`
//! gives each the problem (`Problem`) narrowed to those codes. Each
//! operation also says how stable it is (`x-stability`: `stable` or
//! `experimental`, as an extension in its `#[utoipa::path]`). The file
//! formats of `schemas/` are put in as they are (`FILE_SCHEMAS`). Tests
//! check all of that, and find every route the code adds by a path of its
//! own (`.route("/api/…", …)`, which bypasses the specification): only the
//! WebSocket may. A copy of the specification is checked in as
//! `schemas/openapi.json` (the UI's types are made from it); a test fails
//! when it is stale and writes it anew with `UPDATE_OPENAPI=1`.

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
                       login; reading public data does not. A login is the session cookie \
                       `slotpilot_session` that `POST /api/login` sets (security scheme \
                       `cookieAuth`), or for programs an API token that an administrator made \
                       on the page API tokens (`/api-tokens`), sent as `Authorization: Bearer \
                       <token>` (`bearerAuth`); it has the role the token was made with. \
                       Operations that need a login list both. A bearer header wins over the \
                       cookie, also when its token fails (then there is no login). Requests \
                       that change something are refused from pages of other sites \
                       (`forbidden`, by their `Origin`) unless they carry a token. While an \
                       administrator has opened race control to everyone (the login \
                       settings' `open_race_control`), a request without a valid login has \
                       race control's rights (`GET /api/me` says so); what needs an \
                       administrator still answers `unauthorized` without a login.\n\n\
                       Every error answer is a problem (RFC 9457, `application/problem+json`, \
                       schema `Problem`): its `type` is the address of the code's explanation \
                       in the handbook, `https://element54.github.io/slotpilot/latest/\
                       reference/errors.html#<code>`, with `title`, `status` and `detail` (in \
                       English, for logs and people); some carry `retry_after_s`, `file`, \
                       `reason` or `field` too. Each code has one HTTP status, and each answer \
                       lists the codes it may carry. Besides, any operation may answer `internal` (500), \
                       `bad_request` (400) for a path or query parameter that does not parse, \
                       and `too_large` (413) for a body over its limit; a path under `/api/` \
                       that is no endpoint answers `not_found` (404), a method an endpoint \
                       does not take `method_not_allowed` (405).\n\n\
                       Each operation says how stable it is in `x-stability`. `stable`: what \
                       other programs may build on; from version 1.0 on it changes in ways that \
                       break them only with a new major version, announced before (before 1.0, \
                       with a new minor version). `experimental`: still taking shape; it may \
                       change or go in any release.\n\n\
                       Live data comes over the WebSocket `/ws`, which OpenAPI does not \
                       describe as an operation; its messages are components here. The service \
                       sends JSON text messages of the schema `ServerMessage`, told apart by \
                       `type`: `status` (what changes rarely: speech settings, the track \
                       profile's devices and their connections, a run interrupted by a crash, the mini race, penalty \
                       rules, the profiles to choose from, whether guests may sign up and how \
                       many sign-ups wait, the theme chosen per area with the revision of the look; on connecting, \
                       whenever it changes, \
                       and again with a fresh snapshot to a client that missed messages), \
                       `snapshot` (the race as it stands: on connecting after the status, after \
                       every change and ten times a second while a run is live or the start \
                       lights count down), `announcements` (the race events, after the snapshot that shows them), \
                       `replay` (a saved run race control plays on every display: on \
                       connecting and ten times a second while it plays, `null` once it ends; \
                       the race views show its `snapshot` in place of the race, its `events` \
                       are its race events, which `announcements` never carries), \
                       `heartbeat` (every two seconds, whatever else is sent: hearing nothing \
                       for several seconds means that the connection is dead, so connect anew) \
                       and, while administrators measure how long passes take to show, `probe` \
                       (answered with `probe_ack`). Further types may come in later versions; \
                       ignore those you do not know. Every client gets the same messages; \
                       reading needs no login. A display that replays a saved result for \
                       itself opens `/ws?replay=<result id>` (with `at_ms`, `speed` and \
                       `paused` to begin elsewhere; result 0 is the sample race of \
                       `GET /api/preview/sample`): it gets the status and its own `replay`, \
                       nothing of the race, and steers it with \
                       `replay_control` without a login; other commands are refused there. A client sends commands, the schema `Command`, \
                       as `POST /api/commands` takes them. A command that changes something \
                       needs a login sent with the upgrade request, with a role that may give \
                       it: an API token as `Authorization: Bearer` from any program, or the \
                       login cookie from a page of the service itself (browsers cannot set \
                       the header, and the cookie from a page of another site does not \
                       count). The login is checked again for every command, so a revoked \
                       token counts no more. While race control is open to everyone, a \
                       connection without a login gives race control's commands too, unless \
                       it came from a page of another site. `chaos` and `probe_ack` need none. A refused \
                       command is answered only to its sender, with \
                       `error` and a code of `WsErrorCode`. The service sends WebSocket pings, \
                       which WebSocket libraries answer by themselves while the client reads; \
                       a client that takes or answers nothing for 30 s is dropped. `/ws?display=<name>` \
                       (at most 128 characters) names the client in the service's log, as the \
                       service's own pages do; commands of a client so named are refused with \
                       `too_late`, but for `chaos`, when they were held up on the way for \
                       seconds."
    ),
    components(schemas(
        slotpilot_store::SpeechEntry,
        crate::api::Problem,
        crate::api::ErrorCode,
        crate::protocol::ClientMessage,
        crate::protocol::ServerMessage
    )),
    tags(
        (name = "about", description = "The service, its version and its licences"),
        (name = "auth", description = "Setting up the first administrator, logging in and out, \
                                       one's own password"),
        (name = "users", description = "User accounts and their roles"),
        (name = "tokens", description = "API tokens: logins for programs, each with a role, \
                                         sent as `Authorization: Bearer`"),
        (name = "results", description = "Saved results of finished runs, their exports, \
                                          penalties and lap corrections after the run"),
        (name = "records", description = "Lap records worked out from the saved results"),
        (name = "laps", description = "The lap log: every lap driven on the track, also those of \
                                       runs thrown away and those driven without a run"),
        (name = "statistics", description = "Statistics of drivers, cars and saved teams worked \
                                             out from the saved results, and how much went on \
                                             at the track"),
        (name = "series", description = "Race series: rounds, points schemes, the tables \
                                         worked out from the results assigned, and results \
                                         imported from other installations"),
        (name = "evenings", description = "Race evenings: templates of their sections, the \
                                           evening under way and the overview of each evening \
                                           worked out from its results"),
        (name = "slideshow", description = "The slide show of race views while nothing is under \
                                            way: what its slides show, its settings and its own \
                                            images"),
        (name = "signups", description = "Guests signing themselves up by QR code: the sign-up \
                                          desk, the guests' form and race control's decisions"),
        (name = "run", description = "The run under way"),
        (name = "race", description = "Race control's commands: starting, pausing and ending \
                                       runs, setting up the next one, penalties, lap \
                                       corrections, the simulator; and chaos, which anyone may \
                                       call; and the log of who gave which"),
        (name = "drivers", description = "Drivers with their photos, and moving them between \
                                          services"),
        (name = "cars", description = "Cars, and moving them between services"),
        (name = "teams", description = "Saved teams of drivers"),
        (name = "profiles", description = "Track and race profiles: their files, edited, \
                                           imported and deleted"),
        (name = "presets", description = "Saved presets of race views, opened by link or QR \
                                          code"),
        (name = "preview", description = "What previews of the race views show: the sample \
                                          race built into the service"),
        (name = "speech", description = "Announcements spoken by the service for the displays"),
        (name = "diagnostics", description = "Testing the wiring of the track and a connector \
                                              by hand"),
        (name = "controller", description = "The OSRP device of the chosen track profile: what \
                                             it is, its settings, restarting it"),
        (name = "backup", description = "Backing up and restoring everything in one ZIP file"),
        (name = "data-imports", description = "Taking over the data of another race program: its \
                                               files uploaded, looked at, chosen from, imported \
                                               and taken back"),
        (name = "series-packages", description = "Taking over the package of a series another \
                                                  installation wrote: uploaded, matched with \
                                                  what is here, tried out and imported"),
        (name = "extensions", description = "Extension packages such as themes: uploaded, \
                                             listed, exported and deleted, and their files"),
        (name = "themes", description = "Themes, the look of the pages: which there are, what \
                                         each sets, and the theme chosen for the display and \
                                         for the interface"),
        (name = "layouts", description = "Layouts, race views of one's own made of blocks: \
                                          which there are, what each shows, making and changing \
                                          them"),
        (name = "views", description = "What displays need to show the race views of \
                                        packages"),
        (name = "plugins", description = "Plugins, race views and blocks of one's own in \
                                          JavaScript: which there are, what each carries, their \
                                          settings and their logs"),
        (name = "certificates", description = "Certificate designs of one's own: which there \
                                               are and what each shows, for printing \
                                               certificates"),
        (name = "service", description = "How the service runs, its last log lines, stopping \
                                          and restarting it"),
        (name = "settings", description = "Settings of the service: logins, the browser \
                                           opened at the start, the address for \
                                           displays, speech output, the design \
                                           of certificates, the logo for printouts, how \
                                           long the log of commands is kept"),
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
    // Extensions shown: each operation's `x-stability`. A filter, as the page
    // holds only the operations in sight, so the browser finds no others.
    let docs = SwaggerUi::new(DOCS_PATH).config(
        Config::new([SPEC_PATH])
            .validator_url("none")
            .show_extensions(true)
            .filter(true),
    );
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

/// The file formats of `schemas/` that the API takes or gives: the
/// component's name and the hand-written JSON Schema (2020-12, as OpenAPI
/// 3.1 uses), put into the specification as they are instead of being
/// described again.
const FILE_SCHEMAS: &[(&str, &str)] = &[
    (
        "TrackProfile",
        include_str!("../../../schemas/slotpilot.track.v2.schema.json"),
    ),
    (
        "RaceProfile",
        include_str!("../../../schemas/slotpilot.race.v1.schema.json"),
    ),
    (
        "RaceResult",
        include_str!("../../../schemas/slotpilot.result.v1.schema.json"),
    ),
    (
        "DriversFile",
        include_str!("../../../schemas/slotpilot.drivers.v4.schema.json"),
    ),
    (
        "CarsFile",
        include_str!("../../../schemas/slotpilot.cars.v1.schema.json"),
    ),
];

/// Stands for a file format of `FILE_SCHEMAS` in `#[utoipa::path]` and
/// `value_type`: the specification refers to the component of its name,
/// which `finish` fills with the hand-written schema.
macro_rules! file_schema {
    ($type:ident, $name:literal) => {
        #[allow(dead_code)]
        pub(crate) struct $type;

        impl utoipa::PartialSchema for $type {
            fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
                // A stand-in, replaced by `finish`.
                utoipa::openapi::schema::Object::new().into()
            }
        }

        impl utoipa::ToSchema for $type {
            fn name() -> std::borrow::Cow<'static, str> {
                std::borrow::Cow::Borrowed($name)
            }
        }
    };
}

file_schema!(TrackProfileFormat, "TrackProfile");
// A track profile's device's `connection` (`controller` in the `$defs` of
// its schema).
file_schema!(TrackControllerFormat, "TrackProfileController");
file_schema!(RaceProfileFormat, "RaceProfile");
file_schema!(ResultFormat, "RaceResult");
file_schema!(DriversFormat, "DriversFile");
file_schema!(CarsFormat, "CarsFile");

/// A JSON Schema of `schemas/` as components: the schema under `name`, and
/// each of its `$defs` as a component of its own (`name` and the def's name
/// in camel case, e.g. `TrackProfileLane`, `RaceProfileChangeBreach`), so
/// that references within it point to the specification's components and
/// every tool finds them.
fn file_components(name: &str, text: &str) -> Vec<(String, serde_json::Value)> {
    let mut schema: serde_json::Value = serde_json::from_str(text).expect("a JSON Schema");
    let object = schema.as_object_mut().expect("a schema object");
    // The dialect is the specification's own (JSON Schema 2020-12).
    object.remove("$schema");
    let defs = object.remove("$defs").unwrap_or_default();
    // Each part of the def's name with a capital, without underscores.
    let component = |def: &str| {
        let mut joined = name.to_owned();
        for part in def.split('_') {
            let mut chars = part.chars();
            joined.extend(chars.next().map(|c| c.to_ascii_uppercase()));
            joined.push_str(chars.as_str());
        }
        joined
    };
    let mut components = vec![(name.to_owned(), schema)];
    for (def, value) in defs.as_object().into_iter().flatten() {
        components.push((component(def), value.clone()));
    }
    for (_, value) in &mut components {
        point_refs(value, &|target| {
            target
                .strip_prefix("#/$defs/")
                .map(|def| format!("#/components/schemas/{}", component(def)))
        });
    }
    components
}

/// Replaces every `$ref` in `value` for which `to` gives a new target.
fn point_refs(value: &mut serde_json::Value, to: &dyn Fn(&str) -> Option<String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, inner) in map.iter_mut() {
                match (key.as_str(), inner.as_str().and_then(to)) {
                    ("$ref", Some(target)) => *inner = serde_json::Value::String(target),
                    _ => point_refs(inner, to),
                }
            }
        }
        serde_json::Value::Array(items) => {
            for inner in items {
                point_refs(inner, to);
            }
        }
        _ => {}
    }
}

/// The codes of `ErrorCode` that `description` names in backticks, in the
/// order named.
fn codes_named(description: &str) -> Vec<String> {
    let mut codes: Vec<String> = Vec::new();
    for (index, part) in description.split('`').enumerate() {
        let known = crate::api::ErrorCode::ALL
            .iter()
            .any(|code| code.name() == part);
        if index % 2 == 1 && known && !codes.iter().any(|code| code == part) {
            codes.push(part.to_owned());
        }
    }
    codes
}

/// Gives every error answer (status 400 and up) of every operation the
/// problem as `application/problem+json`: the `Problem` component, its
/// `type` narrowed to the codes the answer's description names. Done here
/// rather than in each `#[utoipa::path]`, because utoipa can only refer to
/// a type, and a type per set of codes would part the list from the
/// description.
fn error_bodies(json: &mut serde_json::Value) {
    let operations = json
        .get_mut("paths")
        .and_then(serde_json::Value::as_object_mut)
        .into_iter()
        .flat_map(|paths| paths.values_mut())
        .filter_map(serde_json::Value::as_object_mut)
        .flat_map(|item| item.values_mut());
    for operation in operations {
        let Some(responses) = operation
            .get_mut("responses")
            .and_then(serde_json::Value::as_object_mut)
        else {
            continue;
        };
        for (status, response) in responses.iter_mut() {
            if status.parse::<u16>().is_ok_and(|status| status < 400) {
                continue;
            }
            let codes = codes_named(response["description"].as_str().unwrap_or_default());
            let problem = serde_json::json!({"$ref": "#/components/schemas/Problem"});
            let schema = if codes.is_empty() {
                problem
            } else {
                let types: Vec<String> = codes
                    .iter()
                    .map(|code| format!("{}#{code}", crate::api::ERRORS_URL))
                    .collect();
                serde_json::json!({"allOf": [
                    problem,
                    {"type": "object", "properties": {"type": {"type": "string", "enum": types}}},
                ]})
            };
            response["content"] = serde_json::json!({crate::api::PROBLEM_JSON: {"schema": schema}});
        }
    }
}

/// Operations that take a login without needing one: who is logged in,
/// and the commands, of which `chaos` needs none.
const LOGIN_OPTIONAL: &[&str] = &["getMe", "runCommand"];

/// The ways to log in (`securitySchemes`), and on every operation the ways
/// it takes (`security`), as its description's role says: none for `Role:
/// none.`, else the cookie or an API token, either. Operations of
/// `LOGIN_OPTIONAL` take them without needing one.
fn security(json: &mut serde_json::Value) {
    json["components"]["securitySchemes"] = serde_json::json!({
        "cookieAuth": {
            "type": "apiKey",
            "in": "cookie",
            "name": crate::api::SESSION_COOKIE,
            "description": "The session cookie that `POST /api/login` sets; browsers send it \
                            on their own.",
        },
        "bearerAuth": {
            "type": "http",
            "scheme": "bearer",
            "description": "An API token (`sp_…`) that an administrator made on the page API \
                            tokens, sent as `Authorization: Bearer <token>`.",
        },
    });
    let operations = json
        .get_mut("paths")
        .and_then(serde_json::Value::as_object_mut)
        .into_iter()
        .flat_map(|paths| paths.values_mut())
        .filter_map(serde_json::Value::as_object_mut)
        .flat_map(|item| item.values_mut());
    for operation in operations {
        let description = operation["description"].as_str().unwrap_or_default();
        let id = operation["operationId"].as_str().unwrap_or_default();
        let optional = LOGIN_OPTIONAL.contains(&id);
        if description.contains("Role: none.") && !optional {
            continue;
        }
        let mut ways = vec![
            serde_json::json!({"cookieAuth": []}),
            serde_json::json!({"bearerAuth": []}),
        ];
        if optional {
            ways.push(serde_json::json!({}));
        }
        operation["security"] = serde_json::Value::Array(ways);
    }
}

/// The specification as JSON, as it is served: with the file formats of
/// `FILE_SCHEMAS` it uses, the problem on every error answer
/// (`error_bodies`), and the ways to log in (`security`).
fn finish(spec: utoipa::openapi::OpenApi) -> serde_json::Value {
    let mut json = serde_json::to_value(&spec).expect("the specification turns into JSON");
    error_bodies(&mut json);
    security(&mut json);
    if let Some(schemas) = json
        .pointer_mut("/components/schemas")
        .and_then(serde_json::Value::as_object_mut)
    {
        for (name, text) in FILE_SCHEMAS {
            if !schemas.contains_key(*name) {
                continue;
            }
            for (component, value) in file_components(name, text) {
                schemas.insert(component, value);
            }
        }
    }
    json
}

/// The specification of every described module, made without the states
/// the routes need; `main` serves the same routes.
#[cfg(test)]
pub fn specification() -> serde_json::Value {
    let mut spec = ApiDoc::openapi();
    for module in [
        crate::about_api::router().into_openapi(),
        crate::api::routes().into_openapi(),
        crate::token_api::routes().into_openapi(),
        crate::result_api::routes().into_openapi(),
        crate::statistics_api::routes().into_openapi(),
        crate::activity_api::routes().into_openapi(),
        crate::slideshow_api::routes().into_openapi(),
        crate::signup_api::routes().into_openapi(),
        crate::series_api::routes().into_openapi(),
        crate::evening_api::routes().into_openapi(),
        crate::run_api::routes().into_openapi(),
        crate::command_log_api::routes().into_openapi(),
        crate::lap_log_api::routes().into_openapi(),
        crate::command_api::routes().into_openapi(),
        crate::roster_api::routes().into_openapi(),
        crate::profile_api::routes().into_openapi(),
        crate::print_api::routes().into_openapi(),
        crate::preset_api::routes().into_openapi(),
        crate::qr::router().into_openapi(),
        crate::preview_api::router().into_openapi(),
        crate::speech_api::routes().into_openapi(),
        crate::speech_settings_api::routes().into_openapi(),
        crate::voice_api::routes().into_openapi(),
        crate::browser::routes().into_openapi(),
        crate::display_address::routes().into_openapi(),
        crate::cors::routes().into_openapi(),
        crate::diag_api::routes().into_openapi(),
        crate::controller_api::routes().into_openapi(),
        crate::backup_api::routes().into_openapi(),
        crate::data_import_api::routes().into_openapi(),
        crate::series_package_api::routes().into_openapi(),
        crate::extension_api::routes().into_openapi(),
        crate::theme_api::routes().into_openapi(),
        crate::certificate_api::routes().into_openapi(),
        crate::layout_api::routes().into_openapi(),
        crate::views_api::routes().into_openapi(),
        crate::plugin_api::routes().into_openapi(),
        crate::service_api::routes().into_openapi(),
    ] {
        spec.merge(module);
    }
    finish(spec)
}

/// Fails unless `instance` matches `schema` (which may refer to the
/// specification's components), e.g. an answer of the service the schema
/// of its operation.
#[cfg(test)]
pub fn assert_matches(schema: serde_json::Value, instance: &serde_json::Value) {
    let mut root = specification();
    root["x-checked"] = schema;
    root["$ref"] = serde_json::Value::String("#/x-checked".to_owned());
    let validator = jsonschema::draft202012::new(&root).expect("a valid schema");
    let errors: Vec<String> = validator
        .iter_errors(instance)
        .map(|error| format!("{} at {}", error, error.instance_path()))
        .collect();
    assert!(errors.is_empty(), "{errors:#?}\nin {instance}");
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::StatusCode;
    use serde_json::Value;
    use tower::ServiceExt;

    use super::*;
    use crate::test_support;

    /// Routes that are no part of the HTTP API, by path prefix (a path is
    /// covered if it equals one or lies below it): the WebSocket, whose
    /// messages are no REST endpoints, and the user handbook's pages.
    const NOT_IN_THE_API: &[&str] = &["/ws", "/docs"];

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
        let body = test_support::body_bytes(response.into_body()).await;
        serde_json::from_slice(&body).unwrap()
    }

    /// The service's HTTP side as `main` builds it: the described routes,
    /// the UI with its fallback for pages, all compressed.
    fn service(ui: &Path) -> Router {
        crate::compression::compressed(serve(crate::about_api::router()).merge(
            crate::ui::router::<crate::ui::BuiltUi>(crate::assets::Source::Dir(ui.to_owned())),
        ))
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
        let body = test_support::body_bytes(response.into_body()).await;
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
        // The app's content security policy is not the API description's.
        assert!(!page.headers().contains_key(header::CONTENT_SECURITY_POLICY));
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
        assert!(init.contains("\"showExtensions\": true"), "{init}");
        assert!(init.contains("\"filter\": true"), "{init}");

        let missing = fetch(service(ui.path()), "/api/docs/nothing.js", false).await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    }

    /// The API page of the online docs has settings of its own
    /// (`docs/user/online/`), which are to be those of the service's.
    #[test]
    fn the_online_docs_set_up_swagger_ui_alike() {
        let online = include_str!("../../../docs/user/online/swagger-initializer.js");
        for setting in [
            "deepLinking: true",
            "filter: true",
            "showExtensions: true",
            "validatorUrl: 'none'",
        ] {
            assert!(online.contains(setting), "{setting}");
        }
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

    /// A validator for instances of component `name` of `spec`.
    fn component_validator(spec: &Value, name: &str) -> jsonschema::Validator {
        let mut root = spec.clone();
        root["$ref"] = Value::String(format!("#/components/schemas/{name}"));
        jsonschema::draft202012::new(&root).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    #[test]
    fn the_specification_is_valid() {
        let spec = specification();

        // What utoipa made reads back as an OpenAPI document; the
        // hand-written file formats use JSON Schema beyond its model and
        // are checked below.
        let mut made = spec.clone();
        let schemas = made["components"]["schemas"].as_object_mut().unwrap();
        let file_formats: Vec<String> = schemas
            .keys()
            .filter(|name| FILE_SCHEMAS.iter().any(|(file, _)| name.starts_with(file)))
            .cloned()
            .collect();
        for name in &file_formats {
            schemas.insert(name.clone(), serde_json::json!({"type": "object"}));
        }
        for (name, schema) in made["components"]["schemas"].as_object().unwrap() {
            let parsed: Result<utoipa::openapi::RefOr<utoipa::openapi::schema::Schema>, _> =
                serde_json::from_value(schema.clone());
            assert!(parsed.is_ok(), "{name}: {schema}");
        }
        let parsed: utoipa::openapi::OpenApi = serde_json::from_value(made).unwrap();
        assert!(!parsed.paths.paths.is_empty());

        // Every schema is a valid JSON Schema 2020-12, and its references
        // resolve within the document.
        for (name, schema) in spec["components"]["schemas"].as_object().unwrap() {
            if let Err(error) = jsonschema::draft202012::meta::validate(schema) {
                panic!("{name} is no valid JSON Schema: {error}");
            }
            component_validator(&spec, name);
        }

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

    /// Every error answer of every operation: `(method, path, status,
    /// response)`.
    fn error_answers(spec: &Value) -> Vec<(String, String, u16, &Value)> {
        let mut found = Vec::new();
        for (method, path, operation) in operations(spec) {
            for (status, response) in operation["responses"].as_object().unwrap() {
                let status: u16 = status
                    .parse()
                    .unwrap_or_else(|_| panic!("{method} {path}: status {status}"));
                if status >= 400 {
                    found.push((method.clone(), path.clone(), status, response));
                }
            }
        }
        found
    }

    #[test]
    fn every_error_answer_is_a_problem() {
        let spec = specification();
        let problem = &spec["components"]["schemas"]["Problem"];
        assert_eq!(
            problem["required"],
            serde_json::json!(["type", "title", "status", "detail"])
        );
        let codes = spec["components"]["schemas"]["ErrorCode"]["enum"]
            .as_array()
            .unwrap();
        assert_eq!(codes.len(), crate::api::ErrorCode::ALL.len());
        let validator = component_validator(&spec, "Problem");
        let unauthorized = crate::test_support::problem(crate::api::ErrorCode::Unauthorized);
        assert!(validator.is_valid(&unauthorized));
        let mut waiting = crate::test_support::problem(crate::api::ErrorCode::TooManyAttempts);
        waiting["retry_after_s"] = serde_json::json!(3);
        assert!(validator.is_valid(&waiting));
        let mut detailed = unauthorized.clone();
        detailed["file"] = serde_json::json!("theme.json");
        detailed["reason"] = serde_json::json!("forbidden_file");
        detailed["field"] = serde_json::json!("dark.accent");
        assert!(validator.is_valid(&detailed));
        let mut unknown = unauthorized.clone();
        unknown["type"] = serde_json::json!(format!("{}#no_such_code", crate::api::ERRORS_URL));
        assert!(!validator.is_valid(&unknown));
        assert!(!validator.is_valid(&serde_json::json!({"error": "bad_request"})));

        let answers = error_answers(&spec);
        assert!(answers.len() > 100, "{}", answers.len());
        let mut wrong = Vec::new();
        for (method, path, status, response) in answers {
            let content = response["content"].as_object().unwrap();
            assert_eq!(
                content.keys().collect::<Vec<_>>(),
                [crate::api::PROBLEM_JSON],
                "{method} {path} {status}"
            );
            let schema = &content[crate::api::PROBLEM_JSON]["schema"];
            let (base, listed) = match schema.get("allOf") {
                Some(parts) => (&parts[0], parts[1]["properties"]["type"]["enum"].clone()),
                None => (schema, Value::Null),
            };
            assert_eq!(
                base["$ref"], "#/components/schemas/Problem",
                "{method} {path} {status}: {response}"
            );
            // The codes it names, each one of this status.
            let Some(listed) = listed.as_array() else {
                wrong.push(format!(
                    "{method} {path} {status} names no code: {}",
                    response["description"]
                ));
                continue;
            };
            for url in listed {
                let code = crate::test_support::code_of(&serde_json::json!({"type": url}));
                let code: crate::api::ErrorCode = serde_json::from_value(code).unwrap();
                if code.status().as_u16() != status {
                    wrong.push(format!("{method} {path}: `{}` is no {status}", code.name()));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn operations_that_need_a_login_take_the_cookie_or_a_token() {
        let spec = specification();
        let schemes = &spec["components"]["securitySchemes"];
        assert_eq!(
            schemes["cookieAuth"],
            serde_json::json!({
                "type": "apiKey",
                "in": "cookie",
                "name": "slotpilot_session",
                "description": schemes["cookieAuth"]["description"],
            })
        );
        assert_eq!(schemes["bearerAuth"]["type"], "http");
        assert_eq!(schemes["bearerAuth"]["scheme"], "bearer");
        let either = serde_json::json!([{"cookieAuth": []}, {"bearerAuth": []}]);
        let optional = serde_json::json!([{"cookieAuth": []}, {"bearerAuth": []}, {}]);
        let mut public = 0;
        for (method, path, operation) in operations(&spec) {
            let description = operation["description"].as_str().unwrap();
            let id = operation["operationId"].as_str().unwrap();
            let security = operation.get("security");
            if LOGIN_OPTIONAL.contains(&id) {
                assert_eq!(security, Some(&optional), "{method} {path}");
            } else if description.contains("Role: none.") {
                public += 1;
                assert_eq!(security, None, "{method} {path}");
            } else {
                assert_eq!(security, Some(&either), "{method} {path}");
            }
        }
        assert!(public > 10, "{public}");
        assert_eq!(spec["paths"]["/api/users"]["get"]["security"], either);
        assert_eq!(spec["paths"]["/api/results"]["get"].get("security"), None);
        assert_eq!(spec["paths"]["/api/me"]["get"]["security"], optional);
        // What utoipa reads back as security.
        let parsed: utoipa::openapi::OpenApi = serde_json::from_value({
            let mut made = spec.clone();
            made["components"]["schemas"] = serde_json::json!({});
            made
        })
        .unwrap();
        assert!(parsed.components.unwrap().security_schemes.len() == 2);
    }

    #[test]
    fn every_operation_says_how_stable_it_is() {
        let spec = specification();
        let mut wrong = Vec::new();
        let mut stable = 0;
        for (method, path, operation) in operations(&spec) {
            match operation["x-stability"].as_str() {
                Some("stable") => stable += 1,
                Some("experimental") => {}
                other => wrong.push(format!("{method} {path}: {other:?}")),
            }
        }
        assert!(
            wrong.is_empty(),
            "give each operation `extensions((\"x-stability\" = json!(\"stable\")))` or \
             `\"experimental\"`: {wrong:#?}"
        );
        assert!(stable > 0);
        let info = spec["info"]["description"].as_str().unwrap();
        assert!(info.contains("`x-stability`"), "{info}");
    }

    #[test]
    fn error_codes_are_described() {
        for code in crate::api::ErrorCode::ALL {
            assert!(code.meaning().ends_with('.'), "{}", code.name());
        }
        let spec = specification();
        let described = spec["components"]["schemas"]["ErrorCode"]["description"]
            .as_str()
            .unwrap();
        assert!(described.contains("- `too_many_attempts` (429): Too many failed logins"));
    }

    /// The components `value` refers to, and those they refer to in turn.
    fn reachable(spec: &Value, value: &Value, found: &mut std::collections::BTreeSet<String>) {
        let mut targets = Vec::new();
        refs(value, String::new(), &mut targets);
        for (_, target) in targets {
            if let Some(name) = target.strip_prefix("#/components/schemas/")
                && found.insert(name.to_owned())
            {
                reachable(spec, &spec["components"]["schemas"][name], found);
            }
        }
    }

    /// Whether `schema` allows `null`.
    fn nullable(schema: &Value) -> bool {
        let null = |schema: &Value| {
            schema["type"] == "null"
                || schema["type"]
                    .as_array()
                    .is_some_and(|types| types.contains(&Value::from("null")))
        };
        null(schema)
            || ["oneOf", "anyOf"]
                .iter()
                .filter_map(|key| schema[key].as_array())
                .any(|parts| parts.iter().any(null))
    }

    /// The fields of `schema` and of the objects within it (the variants
    /// of an enum, the items of an array) that are optional and nullable,
    /// as `at.field`.
    fn optional_and_nullable(schema: &Value, at: &str, found: &mut Vec<String>) {
        let required = schema["required"].as_array().cloned().unwrap_or_default();
        for (field, property) in schema["properties"].as_object().into_iter().flatten() {
            if nullable(property) && !required.contains(&Value::from(field.as_str())) {
                found.push(format!("{at}.{field}"));
            }
            optional_and_nullable(property, &format!("{at}.{field}"), found);
        }
        for key in ["oneOf", "anyOf", "allOf"] {
            for (index, part) in schema[key].as_array().into_iter().flatten().enumerate() {
                optional_and_nullable(part, &format!("{at}/{key}/{index}"), found);
            }
        }
        if let Some(items) = schema.get("items") {
            optional_and_nullable(items, &format!("{at}[]"), found);
        }
    }

    /// An answer's field is either always sent, `null` when empty, or left
    /// out when empty, never both: `Option` fields serde always writes are
    /// `required`, those it skips (`skip_serializing_if`) not nullable, so
    /// that clients made from the specification need not handle both.
    /// Request bodies may take a field missing or `null`.
    #[test]
    fn answer_fields_are_either_required_or_never_null() {
        let spec = specification();
        let mut answers = std::collections::BTreeSet::new();
        let mut requests = std::collections::BTreeSet::new();
        for (_, _, operation) in operations(&spec) {
            reachable(&spec, &operation["responses"], &mut answers);
            reachable(&spec, &operation["requestBody"], &mut requests);
        }
        // What the service sends over the WebSocket is an answer too.
        let messages = serde_json::json!({"$ref": "#/components/schemas/ServerMessage"});
        reachable(&spec, &messages, &mut answers);
        assert!(answers.contains("Snapshot"), "{answers:?}");
        let mut wrong = Vec::new();
        for name in answers.difference(&requests) {
            if FILE_SCHEMAS.iter().any(|(file, _)| name.starts_with(file)) {
                continue;
            }
            optional_and_nullable(&spec["components"]["schemas"][name], name, &mut wrong);
        }
        assert!(
            wrong.is_empty(),
            "optional and nullable: give a field serde always writes \
             #[schema(required = true)], one it skips #[schema(nullable = false)]: {wrong:#?}"
        );
    }

    #[test]
    fn the_file_formats_are_components_of_their_own() {
        let mut spec = ApiDoc::openapi();
        spec.merge(crate::result_api::routes().into_openapi());
        let made = serde_json::to_value(&spec).unwrap();
        let spec = finish(spec);
        let schemas = spec["components"]["schemas"].as_object().unwrap();

        let result = &schemas["RaceResult"];
        assert_eq!(result["properties"]["format"]["const"], "slotpilot.result");
        assert!(result.get("$schema").is_none() && result.get("$defs").is_none());
        assert_eq!(
            result["properties"]["entries"]["items"]["$ref"],
            "#/components/schemas/RaceResultEntry"
        );
        assert!(schemas["RaceResultEntry"].is_object());
        // Names of parts in snake case become camel case.
        let (_, race) = FILE_SCHEMAS[1];
        let parts: Vec<String> = file_components("RaceProfile", race)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert!(
            parts.contains(&"RaceProfileChangeBreach".to_owned()),
            "{parts:?}"
        );
        // Their parts take no name another component has.
        for (name, text) in FILE_SCHEMAS {
            for (component, _) in file_components(name, text).into_iter().skip(1) {
                assert!(
                    made["components"]["schemas"].get(&component).is_none(),
                    "{component} twice"
                );
            }
        }
    }

    #[test]
    fn profiles_and_results_match_their_components() {
        let spec = specification();
        let folder = tempfile::tempdir().unwrap();
        let dir = slotpilot_store::ProfileDir::new(folder.path());
        dir.create_defaults().unwrap();
        let profiles = dir.load();
        let track = component_validator(&spec, "TrackProfile");
        for profile in &profiles.tracks {
            let json: Value = serde_json::from_str(&profile.to_json()).unwrap();
            assert!(track.is_valid(&json), "{json}");
        }
        let race = component_validator(&spec, "RaceProfile");
        for profile in &profiles.races {
            let json: Value = serde_json::from_str(&profile.to_json()).unwrap();
            assert!(race.is_valid(&json), "{json}");
        }
        assert!(!track.is_valid(&serde_json::json!({"format": "slotpilot.track"})));
    }

    /// The checked-in copy of the specification, from which the UI's types
    /// are made (`pnpm gen:api` in `ui/`) and which other programs can read
    /// without a running service.
    const SPEC_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../schemas/openapi.json");

    #[test]
    fn the_specification_file_is_up_to_date() {
        let made = format!(
            "{}\n",
            serde_json::to_string_pretty(&specification()).unwrap()
        );
        if std::env::var_os("UPDATE_OPENAPI").is_some() {
            std::fs::write(SPEC_FILE, &made).unwrap();
        }
        let file = std::fs::read_to_string(SPEC_FILE).unwrap_or_default();
        assert!(
            file == made,
            "schemas/openapi.json is not the specification the code makes; write it anew with \
             `UPDATE_OPENAPI=1 cargo test -p slotpilot-server the_specification_file`, then \
             `pnpm gen:api` in ui/"
        );
    }

    #[test]
    fn the_longest_name_of_an_evening_is_the_one_described() {
        let spec = serde_json::to_value(specification()).unwrap();
        let name = "/components/schemas/EveningInput/properties/name/description";
        let described = spec.pointer(name).unwrap().as_str().unwrap();
        let most = slotpilot_store::MAX_EVENING_NAME_CHARS;
        assert!(
            described.contains(&format!("At most {most} characters")),
            "{described}"
        );
    }

    #[test]
    fn every_route_is_described() {
        let routes = plain_routes();
        let mut bypassing = Vec::new();
        for (file, path) in &routes {
            if !covered(path, NOT_IN_THE_API) {
                bypassing.push(format!("{file}: {path}"));
            }
        }
        assert!(
            bypassing.is_empty(),
            "routes missing from the specification; describe them with \
             #[utoipa::path] and add them with routes!: {bypassing:?}"
        );

        for prefix in NOT_IN_THE_API {
            assert!(
                routes.iter().any(|(_, path)| covered(path, &[prefix])),
                "no route left below {prefix}: take it off NOT_IN_THE_API"
            );
        }
    }
}
