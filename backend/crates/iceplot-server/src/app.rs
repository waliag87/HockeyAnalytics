use std::path::PathBuf;
use std::time::Duration;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderName, HeaderValue, Method, Request, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, patch, post};
use tower_http::compression::CompressionLayer;
use tower_http::cors::{Any, CorsLayer};
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;

use crate::ApiError;
use crate::routes::{auth, catalog, charts, skaters, teams};
use crate::session::{AuthState, same_origin_only};
use crate::stats::Stats;

#[derive(Debug, Clone)]
pub struct AppState {
    pub stats: Stats,
    pub auth: AuthState,
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Built front end to serve, if any. Unknown paths fall back to `index.html`
    /// so client-side routes work on reload.
    pub static_dir: Option<PathBuf>,
    pub request_timeout: Duration,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            static_dir: None,
            request_timeout: Duration::from_secs(15),
        }
    }
}

const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; \
     style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; \
     connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";

/// Public, read-only data. Any site may read it (no credentials are involved).
fn data_routes() -> Router<AppState> {
    Router::new()
        .route("/health", get(catalog::health))
        .route("/v1/catalog", get(catalog::catalog))
        .route("/v1/skaters", get(skaters::table))
        .route("/v1/skaters/cards", get(skaters::cards))
        .route("/v1/skaters/search", get(skaters::search))
        .route("/v1/teams", get(teams::table))
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods([Method::GET]),
        )
}

/// Largest JSON body the account routes accept; a saved chart is well under 3 KiB.
const ACCOUNT_BODY_LIMIT: usize = 16 * 1024;

/// Accounts and saved charts. Same-origin only for anything that changes state (no
/// CORS), never cached, small bodies. Signing in is two `GET` navigations through
/// Google, which the same-origin check lets through by design (see
/// [`same_origin_only`]).
fn account_routes() -> Router<AppState> {
    Router::new()
        .route("/v1/auth/google/start", get(auth::google_start))
        .route("/v1/auth/google/callback", get(auth::google_callback))
        .route("/v1/auth/logout", post(auth::logout))
        .route("/v1/auth/me", get(auth::me).delete(auth::delete_account))
        .route("/v1/charts", get(charts::list).post(charts::save))
        .route(
            "/v1/charts/{id}",
            patch(charts::rename).delete(charts::delete),
        )
        .layer(middleware::from_fn(same_origin_only))
        .layer(DefaultBodyLimit::max(ACCOUNT_BODY_LIMIT))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

fn api_routes() -> Router<AppState> {
    Router::new()
        .merge(data_routes())
        .merge(account_routes())
        .fallback(|| async { ApiError::NotFound("There is no API endpoint at this path.".into()) })
}

/// Caching for the front end. Fingerprinted build assets (`/assets/name-hash.js`) never
/// change, so they are cached for a year; everything else without its own policy (the
/// HTML shell, `theme-init.js`) is revalidated on each load so a new deploy shows at once.
async fn cache_static_assets(request: Request<axum::body::Body>, next: Next) -> Response {
    let immutable = request.uri().path().starts_with("/assets/");
    let mut response = next.run(request).await;
    if !response.status().is_success() {
        return response;
    }
    let headers = response.headers_mut();
    if immutable {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=31536000, immutable"),
        );
    } else if !headers.contains_key(header::CACHE_CONTROL) {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    }
    response
}

pub fn router(state: AppState, config: &AppConfig) -> Router {
    let request_id = HeaderName::from_static("x-request-id");
    let mut app = Router::new().nest("/api", api_routes()).with_state(state);

    if let Some(dir) = &config.static_dir {
        let spa = ServeDir::new(dir).fallback(ServeFile::new(dir.join("index.html")));
        app = app
            .fallback_service(spa)
            .layer(middleware::from_fn(cache_static_assets));
    }

    app.layer(SetResponseHeaderLayer::if_not_present(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    ))
    .layer(SetResponseHeaderLayer::overriding(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    ))
    .layer(SetResponseHeaderLayer::overriding(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    ))
    .layer(SetResponseHeaderLayer::overriding(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    ))
    .layer(CompressionLayer::new())
    .layer(TimeoutLayer::with_status_code(
        axum::http::StatusCode::REQUEST_TIMEOUT,
        config.request_timeout,
    ))
    .layer(TraceLayer::new_for_http())
    .layer(PropagateRequestIdLayer::new(request_id.clone()))
    .layer(SetRequestIdLayer::new(request_id, MakeRequestUuid))
}
