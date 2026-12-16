//! Signing in with Google, signing out, and managing the signed-in account.
//!
//! Sign-in is two browser navigations, not API calls:
//!
//! 1. `GET /api/v1/auth/google/start?return_to=/path` creates a sign-in attempt
//!    (`state`, `nonce`, PKCE verifier), stores it server-side, ties it to the browser
//!    with a ten-minute cookie holding `state`, and redirects to Google.
//! 2. Google redirects back to `GET /api/v1/auth/google/callback?code&state`. The
//!    attempt is consumed (once only), the code is exchanged, the ID token verified,
//!    the account found or created by its Google subject id, and a session started
//!    before redirecting to `return_to`.
//!
//! Why the attempt lives in the database rather than in a signed cookie: the server
//! needs no signing key to manage and rotate; a row can be deleted when it is used,
//! which makes every attempt single-use (a signed cookie stays valid until it
//! expires); and the cookie carries only an opaque random value, never the nonce or
//! the PKCE verifier.
//!
//! Failures send the browser back to `/sign-in?error=cancelled|failed|unavailable|limited`
//! so people never land on a raw error document. Clients that are not navigating a
//! browser page get a problem document instead.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{RawQuery, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};

use crate::accounts::{AccountsError, Arrival, SignInAttempt, User};
use crate::google::{Challenge, Google, GoogleError, safe_return_to};
use crate::session::{ClientIp, CookiePolicy, SignedIn};
use crate::{ApiError, AppState};

/// Logs an unexpected failure and answers with a generic message, so internals such
/// as SQL errors never reach the client.
pub(crate) fn internal(error: &AccountsError) -> ApiError {
    tracing::error!(%error, "account storage failed");
    ApiError::Internal
}

impl From<AccountsError> for ApiError {
    fn from(error: AccountsError) -> Self {
        match error {
            AccountsError::Invalid(_) => Self::BadRequest(error.to_string()),
            AccountsError::ChartLimit => Self::Conflict(error.to_string()),
            AccountsError::ChartNotFound => Self::NotFound(error.to_string()),
            AccountsError::Database(_) | AccountsError::Random(_) | AccountsError::Task(_) => {
                internal(&error)
            }
        }
    }
}

/// Why a sign-in did not finish. Each has a code the sign-in page explains.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SignInError {
    /// The person chose not to continue at Google.
    Cancelled,
    /// Anything that went wrong: an unknown, reused or expired attempt, a refused code
    /// exchange, an ID token that failed verification, an unverified email address.
    Failed,
    /// Google could not be reached.
    Unreachable,
    /// The server has no Google client configured.
    Unconfigured,
    /// Too many attempts from one address; retry after this many seconds.
    Limited(u64),
}

impl SignInError {
    const fn code(self) -> &'static str {
        match self {
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
            Self::Unreachable | Self::Unconfigured => "unavailable",
            Self::Limited(_) => "limited",
        }
    }

    fn problem(self) -> ApiError {
        match self {
            Self::Cancelled => ApiError::BadRequest("Signing in was cancelled at Google.".into()),
            Self::Failed => ApiError::BadRequest(
                "Signing in with Google did not finish. Start again from the sign-in page.".into(),
            ),
            Self::Unreachable => ApiError::ServiceUnavailable(
                "Google could not be reached. Try again in a moment.".into(),
            ),
            Self::Unconfigured => ApiError::ServiceUnavailable(
                "Sign in with Google is not set up on this server. Its operator needs to set \
                 ICEPLOT_GOOGLE_CLIENT_ID, ICEPLOT_GOOGLE_CLIENT_SECRET and ICEPLOT_PUBLIC_URL."
                    .into(),
            ),
            Self::Limited(seconds) => ApiError::TooManyRequests(seconds),
        }
    }
}

/// Whether the request is a browser loading a page (as opposed to `fetch` or a
/// command-line client), judged by `Sec-Fetch-Mode` or, for older browsers, `Accept`.
fn is_navigation(headers: &HeaderMap) -> bool {
    let text = |name: header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok());
    text(header::HeaderName::from_static("sec-fetch-mode")) == Some("navigate")
        || text(header::ACCEPT).is_some_and(|accept| accept.contains("text/html"))
}

fn redirect(location: &str) -> Response {
    let location =
        HeaderValue::from_str(location).unwrap_or_else(|_| HeaderValue::from_static("/"));
    (StatusCode::FOUND, [(header::LOCATION, location)]).into_response()
}

/// Sends a browser back to the sign-in page to explain `error`, keeping where it was
/// headed; other clients get a problem document. Either way the attempt cookie goes.
fn bounce(
    request: &HeaderMap,
    cookie: CookiePolicy,
    error: SignInError,
    return_to: &str,
) -> Response {
    let mut response = if is_navigation(request) {
        let mut location = format!("/sign-in?error={}", error.code());
        if return_to != "/" {
            location.push_str("&next=");
            location.extend(url::form_urlencoded::byte_serialize(return_to.as_bytes()));
        }
        redirect(&location)
    } else {
        error.problem().into_response()
    };
    response
        .headers_mut()
        .append(header::SET_COOKIE, cookie.clear_attempt());
    response
}

/// Query parameters; the first of a repeated name wins.
fn params(raw: Option<&str>) -> HashMap<String, String> {
    let mut params = HashMap::new();
    for (name, value) in url::form_urlencoded::parse(raw.unwrap_or_default().as_bytes()) {
        params
            .entry(name.into_owned())
            .or_insert(value.into_owned());
    }
    params
}

/// `GET /api/v1/auth/google/start?return_to=/path`: off to Google.
pub async fn google_start(
    State(state): State<AppState>,
    ip: ClientIp,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    let params = params(query.as_deref());
    let return_to = safe_return_to(params.get("return_to").map(String::as_str));
    let cookie = state.auth.cookie;
    let Some(google) = state.auth.google.clone() else {
        return bounce(&headers, cookie, SignInError::Unconfigured, &return_to);
    };
    if let Err(wait) = state.auth.per_client.hit(&ip.key()) {
        return bounce(&headers, cookie, SignInError::Limited(wait), &return_to);
    }
    match begin(&state, &google, return_to.clone()).await {
        Ok(response) => response,
        Err(error) => bounce(&headers, cookie, error, &return_to),
    }
}

async fn begin(
    state: &AppState,
    google: &Google,
    return_to: String,
) -> Result<Response, SignInError> {
    let challenge = Challenge::generate().map_err(|error| {
        tracing::error!(%error, "could not start a sign-in");
        SignInError::Failed
    })?;
    let attempt = SignInAttempt {
        nonce: challenge.nonce.clone(),
        code_verifier: challenge.code_verifier.clone(),
        return_to,
    };
    state
        .auth
        .accounts
        .save_sign_in_attempt(&challenge.state, attempt)
        .await
        .map_err(|error| {
            internal(&error);
            SignInError::Failed
        })?;
    let mut response = redirect(google.authorization_url(&challenge).as_str());
    let ttl = state.auth.accounts.config().sign_in_ttl;
    response.headers_mut().append(
        header::SET_COOKIE,
        state.auth.cookie.set_attempt(&challenge.state, ttl),
    );
    Ok(response)
}

/// `GET /api/v1/auth/google/callback?code&state` (or `?error&state`): back from Google.
pub async fn google_callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    let params = params(query.as_deref());
    let cookie = state.auth.cookie;
    let Some(google) = state.auth.google.clone() else {
        return bounce(&headers, cookie, SignInError::Unconfigured, "/");
    };
    match finish(&state, &google, &headers, &params).await {
        Ok(response) => response,
        Err((error, return_to)) => bounce(&headers, cookie, error, &return_to),
    }
}

fn digest(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}

async fn finish(
    state: &AppState,
    google: &Google,
    headers: &HeaderMap,
    params: &HashMap<String, String>,
) -> Result<Response, (SignInError, String)> {
    let accounts = &state.auth.accounts;
    let cancelled = params.get("error").is_some_and(|e| e == "access_denied");

    // The `state` must be the one this browser was given when it left for Google.
    // A callback carrying someone else's `state` (a login-CSRF attempt) or arriving
    // after the cookie expired stops here. Digests are compared, so response timing
    // says nothing useful about the cookie's value.
    let returned = params.get("state").map(String::as_str);
    let Some(state_param) = returned
        .zip(state.auth.cookie.attempt(headers))
        .filter(|(given, kept)| digest(given) == digest(kept))
        .map(|(given, _)| given)
    else {
        if cancelled {
            return Err((SignInError::Cancelled, "/".into()));
        }
        tracing::warn!("sign-in callback without a matching attempt cookie");
        return Err((SignInError::Failed, "/".into()));
    };

    let attempt = accounts
        .take_sign_in_attempt(state_param)
        .await
        .map_err(|error| {
            internal(&error);
            (SignInError::Failed, "/".to_owned())
        })?
        .ok_or_else(|| {
            tracing::warn!("sign-in callback for an unknown, used or expired attempt");
            (SignInError::Failed, "/".to_owned())
        })?;
    let return_to = safe_return_to(Some(&attempt.return_to));
    let fail = |error| (error, return_to.clone());

    if let Some(error) = params.get("error") {
        if cancelled {
            return Err(fail(SignInError::Cancelled));
        }
        tracing::warn!(%error, "Google ended the sign-in with an error");
        return Err(fail(SignInError::Failed));
    }
    let code = params
        .get("code")
        .filter(|code| !code.is_empty())
        .ok_or_else(|| fail(SignInError::Failed))?;

    let identity = google
        .exchange(code, &attempt.code_verifier, &attempt.nonce)
        .await
        .map_err(|error| {
            tracing::warn!(%error, "signing in with Google failed");
            fail(match error {
                GoogleError::Unreachable(_) => SignInError::Unreachable,
                _ => SignInError::Failed,
            })
        })?;
    let (user, arrival, token) = accounts
        .sign_in_with_google(identity)
        .await
        .map_err(|error| {
            if let AccountsError::Invalid(_) = error {
                tracing::warn!(%error, "Google sent an unusable identity");
            } else {
                internal(&error);
            }
            fail(SignInError::Failed)
        })?;
    tracing::info!(
        user = user.id,
        new = arrival == Arrival::New,
        "signed in with Google"
    );
    // A session this browser already had is replaced, not left behind.
    if let Some(previous) = state.auth.cookie.token(headers) {
        if let Err(error) = accounts.logout(&previous).await {
            internal(&error);
        }
    }

    let mut response = redirect(&return_to);
    let set = response.headers_mut();
    set.append(header::SET_COOKIE, state.auth.cookie.set(&token));
    set.append(header::SET_COOKIE, state.auth.cookie.clear_attempt());
    Ok(response)
}

fn signed_out(state: &AppState) -> Response {
    let mut response = StatusCode::NO_CONTENT.into_response();
    response
        .headers_mut()
        .insert(header::SET_COOKIE, state.auth.cookie.clear());
    response
}

/// Ends the current session. Succeeds even when already signed out, so the browser's
/// cookie is always cleared.
pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    if let Some(token) = state.auth.cookie.token(&headers) {
        state
            .auth
            .accounts
            .logout(&token)
            .await
            .map_err(|e| internal(&e))?;
    }
    Ok(signed_out(&state))
}

/// The signed-in account: `{id, name, email}`.
pub async fn me(session: SignedIn) -> Json<User> {
    Json(session.user)
}

/// Deletes the signed-in account, its sessions and its saved charts.
pub async fn delete_account(
    State(state): State<AppState>,
    session: SignedIn,
) -> Result<Response, ApiError> {
    state.auth.accounts.delete_account(&session.user).await?;
    tracing::info!(user = session.user.id, "account deleted");
    Ok(signed_out(&state))
}
