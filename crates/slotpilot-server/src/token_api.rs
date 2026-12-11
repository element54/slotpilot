//! API tokens for programs, managed by administrators logged in as a user:
//! `GET /api/tokens` lists them without secrets, `POST /api/tokens` makes
//! one and answers its secret (the only time it is shown), `DELETE
//! /api/tokens/{id}` revokes one at once. A program sends the secret as
//! `Authorization: Bearer <token>` and has the token's role.

use std::time::{Duration, UNIX_EPOCH};

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_store::{ApiToken, utc_timestamp};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiResult, RoleDto, blocking, credential, same_origin_only};
use crate::auth::Auth;

pub fn router(auth: Auth) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(auth)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<Auth> {
    OpenApiRouter::new()
        .routes(routes!(list_tokens, create_token))
        .routes(routes!(revoke_token))
}

fn utc(unix_s: i64) -> String {
    utc_timestamp(UNIX_EPOCH + Duration::from_secs(u64::try_from(unix_s).unwrap_or(0)))
}

/// An API token, without its secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ApiToken)]
pub struct ApiTokenDto {
    pub id: i64,
    /// What the token is for.
    pub name: String,
    /// The role a request with the token has.
    pub role: RoleDto,
    /// When it was made, in UTC (RFC 3339).
    pub created_at: String,
    /// The name of the administrator who made it.
    pub created_by: String,
    /// When it was last used, in UTC (RFC 3339), to the minute; `null`
    /// if never.
    #[schema(required = true)]
    pub last_used_at: Option<String>,
    /// From when on it no longer counts, in UTC (RFC 3339); `null` for
    /// never.
    #[schema(required = true)]
    pub expires_at: Option<String>,
    /// Whether it has expired.
    pub expired: bool,
}

impl ApiTokenDto {
    fn new(token: ApiToken, now: i64) -> Self {
        Self {
            id: token.id,
            name: token.name,
            role: token.role.into(),
            created_at: utc(token.created_at),
            created_by: token.created_by,
            last_used_at: token.last_used_at.map(utc),
            expires_at: token.expires_at.map(utc),
            expired: token.expires_at.is_some_and(|at| at <= now),
        }
    }
}

/// A token to make.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct NewTokenInput {
    /// What the token is for: 1 to 40 characters.
    name: String,
    role: RoleDto,
    /// After how many days it expires: 1 to 3650; never if left out.
    #[serde(default)]
    #[schema(minimum = 1, maximum = 3650)]
    expires_in_days: Option<u32>,
}

/// A new token with its secret.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = NewApiToken)]
struct NewTokenDto {
    token: ApiTokenDto,
    /// The token to send as `Authorization: Bearer <secret>`. Shown only
    /// now: the service keeps only its hash.
    secret: String,
}

/// List API tokens
///
/// Every token, the newest first, without secrets; expired ones too, until
/// they are revoked. Not with an API token (`login_only`).
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/tokens",
    tag = "tokens",
    operation_id = "listApiTokens",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "Every token", body = Vec<ApiTokenDto>),
        (status = UNAUTHORIZED, description = "No valid login (`unauthorized`)"),
        (status = FORBIDDEN, description = "Not an administrator (`forbidden`), or an API \
                                            token (`login_only`)"),
    )
)]
async fn list_tokens(
    State(auth): State<Auth>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<ApiTokenDto>>> {
    let token = credential(&headers);
    let (tokens, now) = blocking(move || Ok((auth.tokens(token.as_deref())?, auth.now()))).await?;
    Ok(Json(
        tokens
            .into_iter()
            .map(|token| ApiTokenDto::new(token, now))
            .collect(),
    ))
}

/// Make an API token
///
/// Answers the token's secret, which is shown only this once. Not with an
/// API token (`login_only`), so that a token cannot make others.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/tokens",
    tag = "tokens",
    operation_id = "createApiToken",
    extensions(("x-stability" = json!("experimental"))),
    request_body = NewTokenInput,
    responses(
        (status = CREATED, description = "The new token with its secret", body = NewTokenDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), a name \
                                              that is not allowed (`invalid_name`) or an \
                                              expiry out of range (`invalid_expiry`)"),
        (status = UNAUTHORIZED, description = "No valid login (`unauthorized`)"),
        (status = FORBIDDEN, description = "Not an administrator, or the request came from a \
                                            page of another site (`forbidden`); an API token \
                                            (`login_only`)"),
    )
)]
async fn create_token(
    State(auth): State<Auth>,
    headers: HeaderMap,
    body: Result<Json<NewTokenInput>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<NewTokenDto>)> {
    let Json(body) = body?;
    let token = credential(&headers);
    let (made, now) = blocking(move || {
        let made = auth.create_token(
            token.as_deref(),
            &body.name,
            body.role.into(),
            body.expires_in_days,
        )?;
        Ok((made, auth.now()))
    })
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(NewTokenDto {
            token: ApiTokenDto::new(made.token, now),
            secret: made.secret,
        }),
    ))
}

/// Revoke an API token
///
/// The token no longer counts from the next request on, also for commands
/// over a WebSocket opened with it. Not with an API token (`login_only`).
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/tokens/{id}",
    tag = "tokens",
    operation_id = "revokeApiToken",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The token's id")),
    responses(
        (status = NO_CONTENT, description = "Revoked"),
        (status = NOT_FOUND, description = "No such token (`unknown_token`)"),
        (status = UNAUTHORIZED, description = "No valid login (`unauthorized`)"),
        (status = FORBIDDEN, description = "Not an administrator, or the request came from a \
                                            page of another site (`forbidden`); an API token \
                                            (`login_only`)"),
    )
)]
async fn revoke_token(
    State(auth): State<Auth>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let token = credential(&headers);
    blocking(move || auth.revoke_token(token.as_deref(), id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::{Method, header};
    use serde_json::{Value, json};
    use slotpilot_store::Database;
    use tower::ServiceExt;

    use super::*;
    use crate::api::SESSION_COOKIE;

    struct Fixture {
        service: Router,
        /// Anna's login, an administrator.
        admin: String,
        /// Max's login, race control.
        staff: String,
    }

    fn fixture() -> Fixture {
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        auth.create_user(
            Some(&admin),
            "Max",
            "max-password",
            slotpilot_store::Role::RaceControl,
        )
        .unwrap();
        let staff = auth
            .login("Max", "max-password", std::net::Ipv4Addr::LOCALHOST.into())
            .unwrap()
            .token;
        Fixture {
            service: router(auth).split_for_parts().0,
            admin,
            staff,
        }
    }

    #[derive(Clone, Copy)]
    enum Login<'a> {
        Cookie(&'a str),
        Bearer(&'a str),
        None,
    }

    impl Fixture {
        async fn call(
            &self,
            method: Method,
            path: &str,
            login: Login<'_>,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::HOST, "track.local:8080");
            request = match login {
                Login::Cookie(token) => {
                    request.header(header::COOKIE, format!("{SESSION_COOKIE}={token}"))
                }
                Login::Bearer(token) => {
                    request.header(header::AUTHORIZATION, format!("Bearer {token}"))
                }
                Login::None => request,
            };
            let body = match body {
                Some(body) => {
                    request = request.header(header::CONTENT_TYPE, "application/json");
                    Body::from(body.to_string())
                }
                None => Body::empty(),
            };
            let response = self
                .service
                .clone()
                .oneshot(request.body(body).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            let value = if bytes.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&bytes).unwrap()
            };
            (status, value)
        }

        async fn create(&self, body: Value) -> (StatusCode, Value) {
            self.call(
                Method::POST,
                "/api/tokens",
                Login::Cookie(&self.admin),
                Some(body),
            )
            .await
        }

        async fn list(&self) -> Value {
            let (status, list) = self
                .call(Method::GET, "/api/tokens", Login::Cookie(&self.admin), None)
                .await;
            assert_eq!(status, StatusCode::OK);
            list
        }
    }

    #[tokio::test]
    async fn administrators_make_list_and_revoke_tokens() {
        let f = fixture();
        let (status, made) = f
            .create(json!({"name": "Timing board", "role": "race_control"}))
            .await;
        assert_eq!(status, StatusCode::CREATED);
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/NewApiToken"}), &made);
        let secret = made["secret"].as_str().unwrap();
        assert!(secret.starts_with("sp_"));
        assert_eq!(made["token"]["name"], "Timing board");
        assert_eq!(made["token"]["role"], "race_control");
        assert_eq!(made["token"]["created_by"], "Anna");
        assert_eq!(made["token"]["expires_at"], Value::Null);
        assert_eq!(made["token"]["last_used_at"], Value::Null);
        assert_eq!(made["token"]["expired"], false);

        let (status, _) = f
            .create(json!({"name": "Overlay", "role": "admin", "expires_in_days": 30}))
            .await;
        assert_eq!(status, StatusCode::CREATED);
        let list = f.list().await;
        crate::openapi::assert_matches(
            json!({"type": "array", "items": {"$ref": "#/components/schemas/ApiToken"}}),
            &list,
        );
        let names: Vec<_> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|token| token["name"].clone())
            .collect();
        assert_eq!(names, [json!("Overlay"), json!("Timing board")]);
        assert!(list[0]["expires_at"].as_str().unwrap().ends_with('Z'));
        assert!(!list.to_string().contains(secret), "no secrets listed");

        let id = made["token"]["id"].as_i64().unwrap();
        let path = format!("/api/tokens/{id}");
        let admin = Login::Cookie(&f.admin);
        assert_eq!(
            f.call(Method::DELETE, &path, admin, None).await,
            (StatusCode::NO_CONTENT, Value::Null)
        );
        assert_eq!(
            f.call(Method::DELETE, &path, admin, None).await,
            (StatusCode::NOT_FOUND, json!({"error": "unknown_token"}))
        );
        assert_eq!(f.list().await.as_array().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn only_administrators_logged_in_manage_tokens() {
        let f = fixture();
        let (_, made) = f.create(json!({"name": "Admin", "role": "admin"})).await;
        let secret = made["secret"].as_str().unwrap();
        let unauthorized = (StatusCode::UNAUTHORIZED, json!({"error": "unauthorized"}));
        let forbidden = (StatusCode::FORBIDDEN, json!({"error": "forbidden"}));
        let login_only = (StatusCode::FORBIDDEN, json!({"error": "login_only"}));
        let body = json!({"name": "x", "role": "admin"});
        for (login, refused) in [
            (Login::None, &unauthorized),
            (Login::Cookie(&f.staff), &forbidden),
            (Login::Bearer(secret), &login_only),
        ] {
            assert_eq!(
                &f.call(Method::GET, "/api/tokens", login, None).await,
                refused
            );
            assert_eq!(
                &f.call(Method::POST, "/api/tokens", login, Some(body.clone()))
                    .await,
                refused
            );
            assert_eq!(
                &f.call(Method::DELETE, "/api/tokens/1", login, None).await,
                refused
            );
        }
    }

    #[tokio::test]
    async fn a_new_token_needs_a_name_and_a_sensible_expiry() {
        let f = fixture();
        for (body, code) in [
            (json!({"name": "", "role": "admin"}), "invalid_name"),
            (
                json!({"name": "x", "role": "admin", "expires_in_days": 0}),
                "invalid_expiry",
            ),
            (
                json!({"name": "x", "role": "admin", "expires_in_days": 3651}),
                "invalid_expiry",
            ),
            (json!({"name": "x", "role": "spectator"}), "bad_request"),
        ] {
            assert_eq!(
                f.create(body).await,
                (StatusCode::BAD_REQUEST, json!({"error": code}))
            );
        }
    }
}
