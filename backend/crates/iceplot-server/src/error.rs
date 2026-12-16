use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use iceplot_core::DomainError;
use serde::Serialize;
use thiserror::Error;

/// Errors returned to API clients as RFC 9457 `application/problem+json` documents.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ApiError {
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    NotFound(String),
    /// Season data has not been loaded.
    #[error("{0}")]
    Unavailable(String),
    /// A feature that is switched off or depends on a service that cannot be reached.
    #[error("{0}")]
    ServiceUnavailable(String),
    /// The request needs a signed-in account, or the credentials were wrong.
    #[error("{0}")]
    Unauthorized(String),
    /// The request came from another site and was refused (cross-site request forgery).
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    UnsupportedMediaType(String),
    #[error("The request body is too large.")]
    PayloadTooLarge,
    /// Too many attempts; the client may retry after this many seconds.
    #[error("Too many attempts. Wait {0} seconds and try again.")]
    TooManyRequests(u64),
    /// An unexpected failure. The detail shown to clients is generic; the cause is logged.
    #[error("Something went wrong on the server. Try again in a moment.")]
    Internal,
}

#[derive(Serialize)]
struct Problem<'a> {
    r#type: &'static str,
    title: &'static str,
    status: u16,
    detail: &'a str,
}

impl ApiError {
    fn status(&self) -> StatusCode {
        match self {
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::Unavailable(_) | Self::ServiceUnavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::UnsupportedMediaType(_) => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::PayloadTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::TooManyRequests(_) => StatusCode::TOO_MANY_REQUESTS,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn title(&self) -> &'static str {
        match self {
            Self::BadRequest(_) => "Invalid request",
            Self::NotFound(_) => "Not found",
            Self::Unavailable(_) => "Data not available yet",
            Self::ServiceUnavailable(_) => "Service unavailable",
            Self::Unauthorized(_) => "Not signed in",
            Self::Forbidden(_) => "Request refused",
            Self::Conflict(_) => "Conflict",
            Self::UnsupportedMediaType(_) => "Unsupported media type",
            Self::PayloadTooLarge => "Request too large",
            Self::TooManyRequests(_) => "Too many attempts",
            Self::Internal => "Server error",
        }
    }
}

/// Storage failures: the cause is logged, and clients learn only whether to retry.
impl From<iceplot_db::DbError> for ApiError {
    fn from(error: iceplot_db::DbError) -> Self {
        use iceplot_db::DbError;
        match error {
            DbError::NoGameLogs { .. } => Self::NotFound(error.to_string()),
            DbError::Pool(_) => {
                tracing::error!(%error, "statistics database unavailable");
                Self::Unavailable(
                    "The statistics database is unavailable. Try again shortly.".into(),
                )
            }
            _ => {
                tracing::error!(%error, "statistics database error");
                Self::Internal
            }
        }
    }
}

impl From<DomainError> for ApiError {
    fn from(error: DomainError) -> Self {
        Self::BadRequest(error.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status();
        let detail = self.to_string();
        let problem = Problem {
            r#type: "about:blank",
            title: self.title(),
            status: status.as_u16(),
            detail: &detail,
        };
        let mut response = (status, Json(problem)).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        if let Self::TooManyRequests(seconds) = self {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }
        response
    }
}
