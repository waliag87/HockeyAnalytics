//! Shared helpers for the HTTP integration tests: a request builder, and a fake Google
//! (wiremock serving a token endpoint and signing keys, with ID tokens signed by RSA
//! keys generated for the test run).
#![allow(
    dead_code,
    unreachable_pub,
    missing_debug_implementations,
    clippy::unwrap_used,
    clippy::expect_used
)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use http_body_util::BodyExt;
use iceplot_db::testing::TestDb;
use iceplot_server::accounts::{Accounts, AccountsConfig, GoogleIdentity};
use iceplot_server::google::{Endpoints, Google, GoogleConfig, pkce_challenge};
use iceplot_server::session::{AuthState, CookiePolicy};
use iceplot_server::{AppConfig, AppState, Stats, router};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use rsa::pkcs1::EncodeRsaPrivateKey;
use rsa::traits::PublicKeyParts;
use serde_json::{Value, json};
use tower::ServiceExt;
use url::Url;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

pub const SESSION: &str = "__Host-iceplot_session";
pub const ATTEMPT: &str = "__Host-iceplot_signin";
pub const CLIENT_ID: &str = "iceplot-test.apps.googleusercontent.com";
pub const CLIENT_SECRET: &str = "test-client-secret";
pub const PUBLIC_URL: &str = "https://iceplot.example";
pub const REDIRECT_URI: &str = "https://iceplot.example/api/v1/auth/google/callback";

fn cookie_policy() -> CookiePolicy {
    CookiePolicy {
        secure: true,
        max_age: Duration::from_secs(3600),
    }
}

fn build(auth: AuthState, test: &TestDb) -> axum::Router {
    router(
        AppState {
            stats: Stats::new(test.db.clone()),
            auth,
        },
        &AppConfig::default(),
    )
}

/// An app without Google configured, its accounts for seeding sessions, and the
/// disposable database behind both, which must outlive them.
pub async fn app() -> (axum::Router, Accounts, TestDb) {
    let test = TestDb::new().await;
    let accounts = Accounts::new(test.db.clone(), AccountsConfig::default());
    (
        build(AuthState::new(accounts.clone(), cookie_policy()), &test),
        accounts,
        test,
    )
}

/// An app that signs in through `google`, allowing `attempts` sign-ins per address.
pub async fn app_with_google(
    google: &FakeGoogle,
    attempts: u32,
) -> (axum::Router, Accounts, TestDb) {
    let test = TestDb::new().await;
    let accounts = Accounts::new(test.db.clone(), AccountsConfig::default());
    let auth = AuthState::new(accounts.clone(), cookie_policy())
        .with_google(google.client())
        .with_client_attempts(attempts);
    (build(auth, &test), accounts, test)
}

/// Signs `subject` in directly through the database, returning the session cookie.
pub async fn session_for(accounts: &Accounts, subject: &str) -> String {
    let (_, _, token) = accounts
        .sign_in_with_google(GoogleIdentity {
            subject: subject.into(),
            email: format!("{subject}@example.com"),
            name: format!("Fan {subject}"),
        })
        .await
        .unwrap();
    format!("{SESSION}={}", token.as_str())
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

impl Reply {
    /// Every `Set-Cookie` header.
    pub fn set_cookies(&self) -> Vec<String> {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().to_owned())
            .collect()
    }

    /// The `Set-Cookie` header for the cookie `name`, if any.
    pub fn set_cookie(&self, name: &str) -> Option<String> {
        self.set_cookies()
            .into_iter()
            .find(|c| c.starts_with(&format!("{name}=")))
    }

    /// The `name=value` pair of a cookie that was set (not cleared), ready to send back.
    pub fn cookie(&self, name: &str) -> Option<String> {
        self.set_cookie(name)
            .filter(|c| !c.contains("Max-Age=0"))
            .map(|c| c.split(';').next().unwrap().to_owned())
    }

    pub fn location(&self) -> &str {
        self.headers[header::LOCATION].to_str().unwrap()
    }
}

pub struct Call<'a> {
    method: Method,
    uri: &'a str,
    body: Option<Value>,
    cookies: Vec<String>,
    headers: Vec<(&'static str, &'a str)>,
}

pub fn call(method: Method, uri: &str) -> Call<'_> {
    Call {
        method,
        uri,
        body: None,
        cookies: Vec::new(),
        headers: Vec::new(),
    }
}

impl<'a> Call<'a> {
    pub fn json(mut self, body: Value) -> Self {
        self.body = Some(body);
        self
    }
    pub fn cookie(mut self, cookie: &str) -> Self {
        self.cookies.push(cookie.to_owned());
        self
    }
    pub fn header(mut self, name: &'static str, value: &'a str) -> Self {
        self.headers.push((name, value));
        self
    }
    /// Sends the headers a browser sends when it follows a link or a redirect from
    /// another site (Google).
    pub fn navigation(self) -> Self {
        self.header("accept", "text/html,application/xhtml+xml,*/*;q=0.8")
            .header("sec-fetch-mode", "navigate")
            .header("sec-fetch-site", "cross-site")
    }
    pub async fn send(self, app: &axum::Router) -> Reply {
        let mut request = Request::builder().method(self.method).uri(self.uri);
        if !self.cookies.is_empty() {
            request = request.header(header::COOKIE, self.cookies.join("; "));
        }
        for (name, value) in self.headers {
            request = request.header(name, value);
        }
        let body = match self.body {
            Some(value) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        let response = app
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Reply {
            status,
            headers,
            body,
        }
    }
}

/// An RSA signing key, as Google keeps its own.
pub struct TestKey {
    pub kid: String,
    encoding: EncodingKey,
    pub jwk: Value,
}

impl TestKey {
    fn generate(kid: &str) -> Self {
        let private = rsa::RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048).unwrap();
        let der = private.to_pkcs1_der().unwrap();
        let jwk = json!({
            "kty": "RSA",
            "use": "sig",
            "alg": "RS256",
            "kid": kid,
            "n": URL_SAFE_NO_PAD.encode(private.n().to_bytes_be()),
            "e": URL_SAFE_NO_PAD.encode(private.e().to_bytes_be()),
        });
        Self {
            kid: kid.into(),
            encoding: EncodingKey::from_rsa_der(der.as_bytes()),
            jwk,
        }
    }

    /// Signs `claims` as an RS256 JWT naming `kid` in its header.
    pub fn sign_as(&self, kid: &str, claims: &Value) -> String {
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(kid.into());
        jsonwebtoken::encode(&header, claims, &self.encoding).unwrap()
    }

    pub fn sign(&self, claims: &Value) -> String {
        self.sign_as(&self.kid, claims)
    }
}

/// Two keys, generated once per test binary: Google's current key and the one it
/// rotates to.
pub static KEYS: LazyLock<[TestKey; 2]> = LazyLock::new(|| {
    [
        TestKey::generate("key-2026-a"),
        TestKey::generate("key-2026-b"),
    ]
});

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Google's ID-token claims for a signed-in account.
pub fn claims(subject: &str, nonce: &str) -> Value {
    json!({
        "iss": "https://accounts.google.com",
        "azp": CLIENT_ID,
        "aud": CLIENT_ID,
        "sub": subject,
        "email": format!("{subject}@gmail.example"),
        "email_verified": true,
        "name": "Sam Reinhart",
        "nonce": nonce,
        "iat": now(),
        "exp": now() + 3600,
    })
}

/// Google, played by wiremock: the token and signing-key endpoints. (The browser's
/// visit to the authorization endpoint is skipped: tests read what the server sent
/// there and come straight back to the callback.)
pub struct FakeGoogle {
    pub server: MockServer,
    jwks: Arc<Mutex<Value>>,
    codes: AtomicU64,
}

impl FakeGoogle {
    /// Publishes `keys` as Google's signing keys.
    pub async fn start(keys: &[&TestKey]) -> Self {
        let google = Self {
            server: MockServer::start().await,
            jwks: Arc::new(Mutex::new(Value::Null)),
            codes: AtomicU64::new(1),
        };
        google.publish(keys);
        let jwks = Arc::clone(&google.jwks);
        Mock::given(method("GET"))
            .and(path("/jwks"))
            .respond_with(move |_: &wiremock::Request| {
                ResponseTemplate::new(200).set_body_json(jwks.lock().unwrap().clone())
            })
            .mount(&google.server)
            .await;
        google
    }

    /// Replaces the published signing keys (a key rotation).
    pub fn publish(&self, keys: &[&TestKey]) {
        *self.jwks.lock().unwrap() =
            json!({ "keys": keys.iter().map(|k| k.jwk.clone()).collect::<Vec<_>>() });
    }

    pub async fn key_fetches(&self) -> usize {
        self.server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.url.path() == "/jwks")
            .count()
    }

    pub fn endpoints(&self) -> Endpoints {
        let url = |p: &str| Url::parse(&format!("{}{p}", self.server.uri())).unwrap();
        Endpoints {
            authorization: Url::parse("https://accounts.google.com/o/oauth2/v2/auth").unwrap(),
            token: url("/token"),
            jwks: url("/jwks"),
            ..Endpoints::google().unwrap()
        }
    }

    pub fn client(&self) -> Google {
        Google::new(
            GoogleConfig::new(CLIENT_ID, CLIENT_SECRET, PUBLIC_URL, self.endpoints()).unwrap(),
        )
        .unwrap()
    }

    /// Makes the token endpoint answer one new code with `id_token`, but only when the
    /// exchange is made properly: this client's id and secret, the registered redirect
    /// URI, and a PKCE verifier that hashes to `code_challenge`. Returns the code.
    pub async fn issue_code(&self, code_challenge: &str, id_token: String) -> String {
        let code = format!("code-{}", self.codes.fetch_add(1, Ordering::Relaxed));
        let challenge = code_challenge.to_owned();
        Mock::given(method("POST"))
            .and(path("/token"))
            .and(body_string_contains(format!("code={code}&")))
            .respond_with(move |request: &wiremock::Request| {
                let form: HashMap<String, String> = url::form_urlencoded::parse(&request.body)
                    .into_owned()
                    .collect();
                let field = |name: &str| form.get(name).map(String::as_str);
                let proper = field("grant_type") == Some("authorization_code")
                    && field("client_id") == Some(CLIENT_ID)
                    && field("client_secret") == Some(CLIENT_SECRET)
                    && field("redirect_uri") == Some(REDIRECT_URI)
                    && field("code_verifier").map(pkce_challenge).as_deref()
                        == Some(challenge.as_str());
                if proper {
                    ResponseTemplate::new(200).set_body_json(json!({
                        "access_token": "unused",
                        "expires_in": 3599,
                        "token_type": "Bearer",
                        "scope": "openid email profile",
                        "id_token": id_token,
                    }))
                } else {
                    ResponseTemplate::new(400).set_body_json(json!({ "error": "invalid_grant" }))
                }
            })
            .up_to_n_times(1)
            .mount(&self.server)
            .await;
        code
    }
}

/// What `/api/v1/auth/google/start` handed the browser.
pub struct Started {
    pub reply: Reply,
    pub query: HashMap<String, String>,
    /// The attempt cookie, `name=value`.
    pub cookie: String,
}

impl Started {
    pub fn state(&self) -> &str {
        &self.query["state"]
    }
    pub fn nonce(&self) -> &str {
        &self.query["nonce"]
    }
    pub fn code_challenge(&self) -> &str {
        &self.query["code_challenge"]
    }
}

pub async fn start(app: &axum::Router, return_to: Option<&str>) -> Started {
    let uri = return_to.map_or_else(
        || "/api/v1/auth/google/start".to_owned(),
        |r| {
            format!(
                "/api/v1/auth/google/start?return_to={}",
                url::form_urlencoded::byte_serialize(r.as_bytes()).collect::<String>()
            )
        },
    );
    let reply = call(Method::GET, &uri)
        .header("accept", "text/html")
        .header("sec-fetch-mode", "navigate")
        .header("sec-fetch-site", "same-origin")
        .send(app)
        .await;
    assert_eq!(reply.status, StatusCode::FOUND, "{}", reply.body);
    let location = Url::parse(reply.location()).unwrap();
    let query = location.query_pairs().into_owned().collect();
    let cookie = reply.cookie(ATTEMPT).expect("an attempt cookie");
    Started {
        reply,
        query,
        cookie,
    }
}

/// Google's redirect back to the callback, as the browser that started `started`.
pub async fn come_back(app: &axum::Router, started: &Started, code: &str) -> Reply {
    let uri = format!(
        "/api/v1/auth/google/callback?state={}&code={code}&scope=openid",
        started.state()
    );
    call(Method::GET, &uri)
        .cookie(&started.cookie)
        .navigation()
        .send(app)
        .await
}

/// The whole round trip: start, Google signs `claims` (given the nonce) with `key`,
/// and the browser comes back.
pub async fn sign_in_with(
    app: &axum::Router,
    google: &FakeGoogle,
    return_to: Option<&str>,
    key: &TestKey,
    claims: impl FnOnce(&str) -> Value,
) -> Reply {
    let started = start(app, return_to).await;
    let token = key.sign(&claims(started.nonce()));
    let code = google.issue_code(started.code_challenge(), token).await;
    come_back(app, &started, &code).await
}

/// Signs in as Google account `subject` and returns the session cookie.
pub async fn sign_in(app: &axum::Router, google: &FakeGoogle, subject: &str) -> String {
    let reply = sign_in_with(app, google, None, &KEYS[0], |nonce| claims(subject, nonce)).await;
    assert_eq!(reply.location(), "/");
    reply.cookie(SESSION).expect("a session cookie")
}

/// Whether the reply sends a browser to the sign-in page with `error`.
pub fn assert_bounced(reply: &Reply, error: &str) {
    assert_eq!(reply.status, StatusCode::FOUND, "{}", reply.body);
    let location = reply.location();
    assert!(
        location.starts_with(&format!("/sign-in?error={error}")),
        "{location}"
    );
    assert!(reply.cookie(SESSION).is_none(), "no session may be started");
    assert!(
        reply
            .set_cookie(ATTEMPT)
            .is_some_and(|c| c.contains("Max-Age=0")),
        "the attempt cookie is cleared"
    );
}
