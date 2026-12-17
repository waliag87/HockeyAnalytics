//! Browser sessions: the cookie that carries a [`SessionToken`], the [`SignedIn`]
//! extractor that resolves it to an account, and protection against cross-site
//! request forgery.
//!
//! Sign-in itself happens at Google (see [`crate::google`] and
//! [`crate::routes::auth`]); once it succeeds, the session works exactly as before.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{ConnectInfo, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::accounts::{Accounts, RateLimiter, SessionToken, User};
use crate::google::{Challenge, Google};
use crate::{ApiError, AppState};

/// Everything the account routes need beyond the database.
#[derive(Debug, Clone)]
pub struct AuthState {
    pub accounts: Accounts,
    pub cookie: CookiePolicy,
    /// Sign in with Google, when it is configured. Without it the sign-in endpoints
    /// answer `503`, while sessions, sign-out and saved charts keep working.
    pub google: Option<Arc<Google>>,
    /// Sign-in attempts (visits to Google) per client address.
    pub per_client: Arc<RateLimiter>,
    /// Take the client address from the last `X-Forwarded-For` entry, which the
    /// reverse proxy in front of the server appends. Only safe behind such a proxy.
    pub trust_forwarded_for: bool,
}

/// Sign-in attempts allowed per client address in each window.
pub const DEFAULT_CLIENT_ATTEMPTS: u32 = 30;
pub const ATTEMPT_WINDOW: Duration = Duration::from_secs(15 * 60);

impl AuthState {
    pub fn new(accounts: Accounts, cookie: CookiePolicy) -> Self {
        Self {
            accounts,
            cookie,
            google: None,
            trust_forwarded_for: false,
            per_client: Arc::new(RateLimiter::new(DEFAULT_CLIENT_ATTEMPTS, ATTEMPT_WINDOW)),
        }
    }

    /// Turns on Sign in with Google.
    #[must_use]
    pub fn with_google(self, google: Google) -> Self {
        Self {
            google: Some(Arc::new(google)),
            ..self
        }
    }

    /// Changes how many sign-in attempts one client address may make per window.
    #[must_use]
    pub fn with_client_attempts(self, attempts: u32) -> Self {
        Self {
            per_client: Arc::new(RateLimiter::new(attempts, ATTEMPT_WINDOW)),
            ..self
        }
    }
}

/// How the session cookie, and the short-lived cookie that ties a sign-in attempt to
/// the browser that started it, are sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CookiePolicy {
    /// Send the cookies only over HTTPS. Off only for plain-HTTP development.
    pub secure: bool,
    pub max_age: Duration,
}

impl CookiePolicy {
    /// The `__Host-` prefix makes browsers insist on `Secure`, `Path=/` and no
    /// `Domain`, so a sibling subdomain can never plant or read the cookie.
    pub const fn name(self) -> &'static str {
        if self.secure {
            "__Host-iceplot_session"
        } else {
            "iceplot_session"
        }
    }

    /// The cookie holding a sign-in attempt's `state` while the browser is at Google.
    pub const fn attempt_name(self) -> &'static str {
        if self.secure {
            "__Host-iceplot_signin"
        } else {
            "iceplot_signin"
        }
    }

    /// `SameSite=Lax` still sends the cookies on the top-level `GET` navigation back
    /// from Google, while keeping them off cross-site subrequests and form posts.
    fn header(self, name: &str, value: &str, max_age: u64) -> HeaderValue {
        let secure = if self.secure { "; Secure" } else { "" };
        let cookie =
            format!("{name}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax{secure}");
        // Values are hex and names are fixed, so the header is always valid.
        HeaderValue::from_str(&cookie).unwrap_or_else(|_| HeaderValue::from_static(""))
    }

    pub fn set(self, token: &SessionToken) -> HeaderValue {
        self.header(self.name(), token.as_str(), self.max_age.as_secs())
    }

    pub fn clear(self) -> HeaderValue {
        self.header(self.name(), "", 0)
    }

    pub fn set_attempt(self, state: &str, max_age: Duration) -> HeaderValue {
        self.header(self.attempt_name(), state, max_age.as_secs())
    }

    pub fn clear_attempt(self) -> HeaderValue {
        self.header(self.attempt_name(), "", 0)
    }

    fn read<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .find(|(found, _)| *found == name)
            .map(|(_, value)| value)
    }

    /// The session token from a request's `Cookie` headers, if well formed.
    pub fn token(self, headers: &HeaderMap) -> Option<SessionToken> {
        Self::read(headers, self.name()).and_then(SessionToken::parse)
    }

    /// The sign-in attempt's `state` from a request's `Cookie` headers, if well formed.
    pub fn attempt(self, headers: &HeaderMap) -> Option<String> {
        Self::read(headers, self.attempt_name())
            .filter(|state| Challenge::is_well_formed_state(state))
            .map(str::to_owned)
    }
}

/// The signed-in account making a request, and the session it used.
/// Rejects with `401` when there is no live session.
#[derive(Debug, Clone)]
pub struct SignedIn {
    pub user: User,
    pub token: SessionToken,
}

impl FromRequestParts<AppState> for SignedIn {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let signed_out = || ApiError::Unauthorized("Sign in to use your saved charts.".into());
        let token = state
            .auth
            .cookie
            .token(&parts.headers)
            .ok_or_else(signed_out)?;
        let user = state
            .auth
            .accounts
            .session_user(&token)
            .await
            .map_err(|e| crate::routes::auth::internal(&e))?
            .ok_or_else(signed_out)?;
        Ok(Self { user, token })
    }
}

/// The client's address, for rate limiting. Falls back to "unknown" when the server
/// was not started with connection info (as in tests), which still limits in aggregate.
#[derive(Debug, Clone, Copy)]
pub struct ClientIp(pub Option<IpAddr>);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = std::convert::Infallible;

    fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        let forwarded = state
            .auth
            .trust_forwarded_for
            .then(|| last_forwarded_for(&parts.headers))
            .flatten();
        let ip = forwarded.or_else(|| {
            parts
                .extensions
                .get::<ConnectInfo<SocketAddr>>()
                .map(|ConnectInfo(addr)| addr.ip())
        });
        std::future::ready(Ok(Self(ip)))
    }
}

/// The address the nearest proxy saw: the last entry of the last `X-Forwarded-For`.
fn last_forwarded_for(headers: &HeaderMap) -> Option<IpAddr> {
    headers
        .get_all("x-forwarded-for")
        .iter()
        .next_back()?
        .to_str()
        .ok()?
        .rsplit(',')
        .next()?
        .trim()
        .parse()
        .ok()
}

impl ClientIp {
    pub fn key(self) -> String {
        self.0
            .map_or_else(|| "ip:unknown".to_owned(), |ip| format!("ip:{ip}"))
    }
}

/// Refuses state-changing requests that a browser reports as coming from another site.
///
/// Browsers label requests with `Sec-Fetch-Site` and `Origin`; a forged cross-site
/// request cannot remove either. Requests carrying neither come from non-browser
/// clients, which hold no victim's cookies, and are let through. This sits alongside
/// `SameSite=Lax` cookies and JSON-only bodies as a third, independent defence.
///
/// Safe methods always pass. That matters for Sign in with Google: the callback is a
/// cross-site top-level `GET` from Google, and is protected by its one-time `state`
/// bound to the browser's cookie instead.
pub async fn same_origin_only(request: Request, next: Next) -> Response {
    if is_cross_site(request.method(), request.headers()) {
        return ApiError::Forbidden(
            "This request came from another site, so it was refused. Use Iceplot directly.".into(),
        )
        .into_response();
    }
    next.run(request).await
}

fn is_cross_site(method: &Method, headers: &HeaderMap) -> bool {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return false;
    }
    let text = |name| {
        headers
            .get(name)
            .and_then(|v: &HeaderValue| v.to_str().ok())
    };
    if let Some(site) = text(header::HeaderName::from_static("sec-fetch-site")) {
        return !matches!(site, "same-origin" | "none");
    }
    match (text(header::ORIGIN), text(header::HOST)) {
        (None, _) => false,
        (Some(origin), Some(host)) => origin
            .split_once("://")
            .is_none_or(|(_, authority)| !authority.eq_ignore_ascii_case(host)),
        (Some(_), None) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(*name, HeaderValue::from_str(value).unwrap());
        }
        map
    }

    #[test]
    fn lets_the_navigation_back_from_google_through() {
        // The callback is a top-level GET from accounts.google.com.
        let from_google = headers(&[
            ("sec-fetch-site", "cross-site"),
            ("sec-fetch-mode", "navigate"),
            ("origin", "https://accounts.google.com"),
            ("host", "iceplot.example"),
        ]);
        assert!(!is_cross_site(&Method::GET, &from_google));
        assert!(is_cross_site(&Method::POST, &from_google));
        assert!(is_cross_site(&Method::DELETE, &from_google));
    }

    #[test]
    fn reads_only_safe_methods_without_checks() {
        let evil = headers(&[("sec-fetch-site", "cross-site")]);
        assert!(!is_cross_site(&Method::GET, &evil));
        assert!(is_cross_site(&Method::POST, &evil));
        assert!(is_cross_site(
            &Method::DELETE,
            &headers(&[("sec-fetch-site", "same-site")])
        ));
        assert!(!is_cross_site(
            &Method::POST,
            &headers(&[("sec-fetch-site", "same-origin")])
        ));
    }

    #[test]
    fn falls_back_to_comparing_origin_with_host() {
        let same = headers(&[
            ("origin", "https://iceplot.example"),
            ("host", "iceplot.example"),
        ]);
        assert!(!is_cross_site(&Method::POST, &same));
        let other = headers(&[
            ("origin", "https://evil.example"),
            ("host", "iceplot.example"),
        ]);
        assert!(is_cross_site(&Method::POST, &other));
        let opaque = headers(&[("origin", "null"), ("host", "iceplot.example")]);
        assert!(is_cross_site(&Method::POST, &opaque));
        // Non-browser clients send neither header.
        assert!(!is_cross_site(&Method::POST, &HeaderMap::new()));
    }

    #[test]
    fn reads_the_proxy_appended_address() {
        let h = headers(&[("x-forwarded-for", "203.0.113.9, 198.51.100.7")]);
        assert_eq!(
            last_forwarded_for(&h),
            Some("198.51.100.7".parse().unwrap())
        );
        assert_eq!(
            last_forwarded_for(&headers(&[("x-forwarded-for", "junk")])),
            None
        );
        assert_eq!(last_forwarded_for(&HeaderMap::new()), None);
    }

    #[test]
    fn builds_hardened_cookies() {
        let policy = CookiePolicy {
            secure: true,
            max_age: Duration::from_secs(60),
        };
        let token = SessionToken::parse(&"a".repeat(64)).unwrap();
        let set = policy.set(&token);
        assert_eq!(
            set.to_str().unwrap(),
            format!(
                "__Host-iceplot_session={}; Path=/; Max-Age=60; HttpOnly; SameSite=Lax; Secure",
                "a".repeat(64)
            )
        );
        assert!(policy.clear().to_str().unwrap().contains("Max-Age=0"));
        let dev = CookiePolicy {
            secure: false,
            ..policy
        };
        assert!(!dev.set(&token).to_str().unwrap().contains("Secure"));
    }

    #[test]
    fn builds_and_reads_the_sign_in_attempt_cookie() {
        let policy = CookiePolicy {
            secure: true,
            max_age: Duration::from_secs(60),
        };
        let state = "c".repeat(64);
        assert_eq!(
            policy
                .set_attempt(&state, Duration::from_secs(600))
                .to_str()
                .unwrap(),
            format!(
                "__Host-iceplot_signin={state}; Path=/; Max-Age=600; HttpOnly; SameSite=Lax; Secure"
            )
        );
        assert!(
            policy
                .clear_attempt()
                .to_str()
                .unwrap()
                .starts_with("__Host-iceplot_signin=; Path=/; Max-Age=0")
        );
        let cookies = headers(&[(
            "cookie",
            &format!(
                "__Host-iceplot_session={}; __Host-iceplot_signin={state}",
                "a".repeat(64)
            ),
        )]);
        assert_eq!(policy.attempt(&cookies), Some(state));
        assert!(
            policy
                .attempt(&headers(&[("cookie", "__Host-iceplot_signin=junk")]))
                .is_none()
        );
    }

    #[test]
    fn finds_the_session_among_other_cookies() {
        let policy = CookiePolicy {
            secure: false,
            max_age: Duration::from_secs(60),
        };
        let token = "b".repeat(64);
        let found = policy.token(&headers(&[(
            "cookie",
            &format!("theme=dark; iceplot_session={token}"),
        )]));
        assert_eq!(found.map(|t| t.as_str().to_owned()), Some(token.clone()));
        // The secure policy only trusts its prefixed name.
        let secure = CookiePolicy {
            secure: true,
            ..policy
        };
        assert!(
            secure
                .token(&headers(&[("cookie", &format!("iceplot_session={token}"))]))
                .is_none()
        );
        assert!(
            policy
                .token(&headers(&[("cookie", "iceplot_session=not-a-token")]))
                .is_none()
        );
    }
}
