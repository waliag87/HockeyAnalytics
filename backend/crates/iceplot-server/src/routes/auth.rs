//! Creating accounts, signing in and out, and managing the signed-in account.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use crate::accounts::{AccountsError, SessionToken, User};
use crate::extract::ApiJson;
use crate::session::{ClientIp, SignedIn};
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
            AccountsError::Invalid(_) | AccountsError::WrongPassword => {
                Self::BadRequest(error.to_string())
            }
            AccountsError::UsernameTaken | AccountsError::ChartLimit => {
                Self::Conflict(error.to_string())
            }
            AccountsError::InvalidCredentials => Self::Unauthorized(error.to_string()),
            AccountsError::ChartNotFound => Self::NotFound(error.to_string()),
            AccountsError::Database(_)
            | AccountsError::Hash(_)
            | AccountsError::Random(_)
            | AccountsError::Task(_) => internal(&error),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credentials {
    username: String,
    password: String,
}

fn signed_in(state: &AppState, status: StatusCode, user: &User, token: &SessionToken) -> Response {
    let mut response = (status, Json(user)).into_response();
    response
        .headers_mut()
        .insert(header::SET_COOKIE, state.auth.cookie.set(token));
    response
}

fn signed_out(state: &AppState) -> Response {
    let mut response = StatusCode::NO_CONTENT.into_response();
    response
        .headers_mut()
        .insert(header::SET_COOKIE, state.auth.cookie.clear());
    response
}

pub async fn register(
    State(state): State<AppState>,
    ip: ClientIp,
    ApiJson(body): ApiJson<Credentials>,
) -> Result<Response, ApiError> {
    state
        .auth
        .per_client
        .hit(&ip.key())
        .map_err(ApiError::TooManyRequests)?;
    let (user, token) = state
        .auth
        .accounts
        .register(&body.username, &body.password)
        .await?;
    tracing::info!(username = %user.username, "account created");
    Ok(signed_in(&state, StatusCode::CREATED, &user, &token))
}

pub async fn login(
    State(state): State<AppState>,
    ip: ClientIp,
    ApiJson(body): ApiJson<Credentials>,
) -> Result<Response, ApiError> {
    let username_key = format!("user:{}", body.username.trim().to_ascii_lowercase());
    state
        .auth
        .per_client
        .hit(&ip.key())
        .map_err(ApiError::TooManyRequests)?;
    state
        .auth
        .per_username
        .hit(&username_key)
        .map_err(ApiError::TooManyRequests)?;
    let (user, token) = state
        .auth
        .accounts
        .login(&body.username, &body.password)
        .await?;
    state.auth.per_username.reset(&username_key);
    Ok(signed_in(&state, StatusCode::OK, &user, &token))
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

pub async fn me(session: SignedIn) -> Json<User> {
    Json(session.user)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PasswordChange {
    current_password: String,
    new_password: String,
}

pub async fn change_password(
    State(state): State<AppState>,
    session: SignedIn,
    ApiJson(body): ApiJson<PasswordChange>,
) -> Result<StatusCode, ApiError> {
    state
        .auth
        .accounts
        .change_password(
            &session.user,
            &body.current_password,
            &body.new_password,
            &session.token,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confirmation {
    password: String,
}

pub async fn delete_account(
    State(state): State<AppState>,
    session: SignedIn,
    ApiJson(body): ApiJson<Confirmation>,
) -> Result<Response, ApiError> {
    state
        .auth
        .accounts
        .delete_account(&session.user, &body.password)
        .await?;
    tracing::info!(username = %session.user.username, "account deleted");
    Ok(signed_out(&state))
}
