#![allow(clippy::unwrap_used)]
//! Accounts and saved charts through the full router: cookies, CSRF defence,
//! rate limits, privacy between accounts and response headers.

use std::time::Duration;

use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use iceplot_db::Db;
use iceplot_server::accounts::{Accounts, AccountsConfig, HashCost};
use iceplot_server::session::{AuthState, CookiePolicy};
use iceplot_server::{AppConfig, AppState, Stats, router};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use tower::ServiceExt;

const COOKIE: &str = "__Host-iceplot_session";

fn app() -> axum::Router {
    let accounts = Accounts::open_in_memory(AccountsConfig {
        hash_cost: HashCost::INSECURE_FOR_TESTS,
        ..AccountsConfig::default()
    })
    .unwrap();
    let cookie = CookiePolicy {
        secure: true,
        max_age: Duration::from_secs(3600),
    };
    router(
        AppState {
            // Account routes never touch statistics; this pool never connects.
            stats: Stats::new(Db::connect("postgres://unused@127.0.0.1:1/unused", 1).unwrap()),
            auth: AuthState::new(accounts, cookie),
        },
        &AppConfig::default(),
    )
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Reply {
    /// The session cookie's `name=value` pair from `Set-Cookie`, ready to send back.
    fn session(&self) -> String {
        let set = self.headers[header::SET_COOKIE].to_str().unwrap();
        set.split(';').next().unwrap().to_owned()
    }
}

struct Call<'a> {
    method: Method,
    uri: &'a str,
    body: Option<Value>,
    cookie: Option<&'a str>,
    headers: Vec<(&'static str, &'a str)>,
}

fn call(method: Method, uri: &str) -> Call<'_> {
    Call {
        method,
        uri,
        body: None,
        cookie: None,
        headers: Vec::new(),
    }
}

impl<'a> Call<'a> {
    fn json(mut self, body: Value) -> Self {
        self.body = Some(body);
        self
    }
    fn cookie(mut self, cookie: &'a str) -> Self {
        self.cookie = Some(cookie);
        self
    }
    fn header(mut self, name: &'static str, value: &'a str) -> Self {
        self.headers.push((name, value));
        self
    }
    async fn send(self, app: &axum::Router) -> Reply {
        let mut request = Request::builder().method(self.method).uri(self.uri);
        if let Some(cookie) = self.cookie {
            request = request.header(header::COOKIE, cookie);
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

async fn register(app: &axum::Router, username: &str) -> String {
    let reply = call(Method::POST, "/api/v1/auth/register")
        .json(json!({ "username": username, "password": "goals are good" }))
        .send(app)
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    reply.session()
}

#[tokio::test]
async fn registering_signs_in_with_a_hardened_cookie() {
    let app = app();
    let reply = call(Method::POST, "/api/v1/auth/register")
        .json(json!({ "username": "sam", "password": "goals are good" }))
        .send(&app)
        .await;
    assert_eq!(reply.status, StatusCode::CREATED);
    assert_eq!(reply.body["username"], "sam");
    assert!(reply.body["createdAt"].is_string());
    assert!(reply.body.get("id").is_none());
    assert!(reply.body.get("passwordHash").is_none());
    let set = reply.headers[header::SET_COOKIE].to_str().unwrap();
    assert!(set.starts_with(&format!("{COOKIE}=")), "{set}");
    for attribute in [
        "Path=/",
        "HttpOnly",
        "SameSite=Lax",
        "Secure",
        "Max-Age=3600",
    ] {
        assert!(set.contains(attribute), "{attribute} missing from {set}");
    }
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");

    let me = call(Method::GET, "/api/v1/auth/me")
        .cookie(&reply.session())
        .send(&app)
        .await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["username"], "sam");
}

#[tokio::test]
async fn signs_in_and_out() {
    let app = app();
    register(&app, "sam").await;
    let wrong = call(Method::POST, "/api/v1/auth/login")
        .json(json!({ "username": "sam", "password": "nope nope nope" }))
        .send(&app)
        .await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        wrong.headers[header::CONTENT_TYPE],
        "application/problem+json"
    );
    assert!(wrong.headers.get(header::SET_COOKIE).is_none());

    let login = call(Method::POST, "/api/v1/auth/login")
        .json(json!({ "username": "SAM", "password": "goals are good" }))
        .send(&app)
        .await;
    assert_eq!(login.status, StatusCode::OK);
    let session = login.session();

    let logout = call(Method::POST, "/api/v1/auth/logout")
        .cookie(&session)
        .send(&app)
        .await;
    assert_eq!(logout.status, StatusCode::NO_CONTENT);
    assert!(
        logout.headers[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    let me = call(Method::GET, "/api/v1/auth/me")
        .cookie(&session)
        .send(&app)
        .await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);

    // Signing out twice is harmless.
    let again = call(Method::POST, "/api/v1/auth/logout").send(&app).await;
    assert_eq!(again.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn explains_registration_problems() {
    let app = app();
    register(&app, "sam").await;
    let taken = call(Method::POST, "/api/v1/auth/register")
        .json(json!({ "username": "Sam", "password": "goals are good" }))
        .send(&app)
        .await;
    assert_eq!(taken.status, StatusCode::CONFLICT);
    assert!(taken.body["detail"].as_str().unwrap().contains("taken"));

    let weak = call(Method::POST, "/api/v1/auth/register")
        .json(json!({ "username": "new", "password": "short" }))
        .send(&app)
        .await;
    assert_eq!(weak.status, StatusCode::BAD_REQUEST);
    assert!(weak.body["detail"].as_str().unwrap().contains("at least 8"));

    let extra = call(Method::POST, "/api/v1/auth/register")
        .json(json!({ "username": "new", "password": "goals are good", "admin": true }))
        .send(&app)
        .await;
    assert_eq!(extra.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn requires_json_bodies() {
    let app = app();
    let form = call(Method::POST, "/api/v1/auth/login")
        .header("content-type", "application/x-www-form-urlencoded")
        .send(&app)
        .await;
    assert_eq!(form.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(
        form.headers[header::CONTENT_TYPE],
        "application/problem+json"
    );
}

#[tokio::test]
async fn refuses_cross_site_writes() {
    let app = app();
    let session = register(&app, "sam").await;
    let forged = call(Method::POST, "/api/v1/charts")
        .cookie(&session)
        .header("sec-fetch-site", "cross-site")
        .json(json!({ "kind": "card", "title": "Forged", "query": "" }))
        .send(&app)
        .await;
    assert_eq!(forged.status, StatusCode::FORBIDDEN);
    let other_origin = call(Method::DELETE, "/api/v1/charts/1")
        .cookie(&session)
        .header("origin", "https://evil.example")
        .header("host", "iceplot.example")
        .send(&app)
        .await;
    assert_eq!(other_origin.status, StatusCode::FORBIDDEN);

    let same = call(Method::POST, "/api/v1/charts")
        .cookie(&session)
        .header("sec-fetch-site", "same-origin")
        .json(json!({ "kind": "card", "title": "Mine", "query": "player=1" }))
        .send(&app)
        .await;
    assert_eq!(same.status, StatusCode::CREATED);
}

#[tokio::test]
async fn account_routes_offer_no_cross_origin_access() {
    let app = app();
    let preflight = call(Method::OPTIONS, "/api/v1/charts")
        .header("origin", "https://evil.example")
        .header("access-control-request-method", "POST")
        .send(&app)
        .await;
    assert!(
        preflight
            .headers
            .get("access-control-allow-origin")
            .is_none()
    );
    // Public data stays readable from anywhere.
    let data = call(Method::GET, "/api/health")
        .header("origin", "https://evil.example")
        .send(&app)
        .await;
    assert_eq!(data.headers["access-control-allow-origin"], "*");
}

#[tokio::test]
async fn saves_lists_renames_and_deletes_charts() {
    let app = app();
    let session = register(&app, "sam").await;
    let chart = json!({ "kind": "scatter", "title": "Shooters", "query": "x=ixg&y=goals" });

    let created = call(Method::POST, "/api/v1/charts")
        .cookie(&session)
        .json(chart.clone())
        .send(&app)
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let id = created.body["id"].as_i64().unwrap();
    assert_eq!(
        created.headers[header::LOCATION],
        format!("/api/v1/charts/{id}").as_str()
    );
    assert_eq!(created.body["kind"], "scatter");
    assert_eq!(created.body["query"], "x=ixg&y=goals");

    // The same settings again update rather than duplicate.
    let again = call(Method::POST, "/api/v1/charts")
        .cookie(&session)
        .json(json!({ "kind": "scatter", "title": "Snipers", "query": "x=ixg&y=goals" }))
        .send(&app)
        .await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.body["id"], id);

    let list = call(Method::GET, "/api/v1/charts")
        .cookie(&session)
        .send(&app)
        .await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(list.body["charts"].as_array().unwrap().len(), 1);
    assert_eq!(list.body["charts"][0]["title"], "Snipers");

    let uri = format!("/api/v1/charts/{id}");
    let renamed = call(Method::PATCH, &uri)
        .cookie(&session)
        .json(json!({ "title": "Finishers" }))
        .send(&app)
        .await;
    assert_eq!(renamed.status, StatusCode::OK);
    assert_eq!(renamed.body["title"], "Finishers");

    let deleted = call(Method::DELETE, &uri).cookie(&session).send(&app).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    let gone = call(Method::DELETE, &uri).cookie(&session).send(&app).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    let junk = call(Method::DELETE, "/api/v1/charts/not-a-number")
        .cookie(&session)
        .send(&app)
        .await;
    assert_eq!(junk.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn rejects_unknown_chart_kinds_and_bad_settings() {
    let app = app();
    let session = register(&app, "sam").await;
    for body in [
        json!({ "kind": "pie", "title": "Nope", "query": "" }),
        json!({ "kind": "card", "title": "", "query": "" }),
        json!({ "kind": "card", "title": "Spaces", "query": "a b" }),
    ] {
        let reply = call(Method::POST, "/api/v1/charts")
            .cookie(&session)
            .json(body.clone())
            .send(&app)
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
    }
}

#[tokio::test]
async fn charts_need_a_session_and_stay_private() {
    let app = app();
    let anonymous = call(Method::GET, "/api/v1/charts").send(&app).await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
    let forged = call(Method::GET, "/api/v1/charts")
        .cookie(&format!("{COOKIE}={}", "a".repeat(64)))
        .send(&app)
        .await;
    assert_eq!(forged.status, StatusCode::UNAUTHORIZED);
    // The insecure cookie name is ignored when cookies are secure.
    let owner = register(&app, "owner").await;
    let token = owner.split_once('=').unwrap().1;
    let renamed = call(Method::GET, "/api/v1/charts")
        .cookie(&format!("iceplot_session={token}"))
        .send(&app)
        .await;
    assert_eq!(renamed.status, StatusCode::UNAUTHORIZED);

    let saved = call(Method::POST, "/api/v1/charts")
        .cookie(&owner)
        .json(json!({ "kind": "card", "title": "Mine", "query": "player=1" }))
        .send(&app)
        .await;
    let uri = format!("/api/v1/charts/{}", saved.body["id"]);
    let other = register(&app, "other").await;
    let list = call(Method::GET, "/api/v1/charts")
        .cookie(&other)
        .send(&app)
        .await;
    assert_eq!(list.body["charts"], json!([]));
    let rename = call(Method::PATCH, &uri)
        .cookie(&other)
        .json(json!({ "title": "Stolen" }))
        .send(&app)
        .await;
    assert_eq!(rename.status, StatusCode::NOT_FOUND);
    let delete = call(Method::DELETE, &uri).cookie(&other).send(&app).await;
    assert_eq!(delete.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn changes_the_password_and_signs_out_elsewhere() {
    let app = app();
    let here = register(&app, "sam").await;
    let elsewhere = call(Method::POST, "/api/v1/auth/login")
        .json(json!({ "username": "sam", "password": "goals are good" }))
        .send(&app)
        .await
        .session();

    let wrong = call(Method::PUT, "/api/v1/auth/password")
        .cookie(&here)
        .json(json!({ "currentPassword": "not it at all", "newPassword": "a new password" }))
        .send(&app)
        .await;
    assert_eq!(wrong.status, StatusCode::BAD_REQUEST);

    let changed = call(Method::PUT, "/api/v1/auth/password")
        .cookie(&here)
        .json(json!({ "currentPassword": "goals are good", "newPassword": "a new password" }))
        .send(&app)
        .await;
    assert_eq!(changed.status, StatusCode::NO_CONTENT);
    assert_eq!(
        call(Method::GET, "/api/v1/auth/me")
            .cookie(&here)
            .send(&app)
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        call(Method::GET, "/api/v1/auth/me")
            .cookie(&elsewhere)
            .send(&app)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn deletes_the_account_after_confirming_the_password() {
    let app = app();
    let session = register(&app, "sam").await;
    let refused = call(Method::DELETE, "/api/v1/auth/me")
        .cookie(&session)
        .json(json!({ "password": "wrong" }))
        .send(&app)
        .await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    let deleted = call(Method::DELETE, "/api/v1/auth/me")
        .cookie(&session)
        .json(json!({ "password": "goals are good" }))
        .send(&app)
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert!(
        deleted.headers[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    let login = call(Method::POST, "/api/v1/auth/login")
        .json(json!({ "username": "sam", "password": "goals are good" }))
        .send(&app)
        .await;
    assert_eq!(login.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn limits_repeated_sign_in_attempts() {
    let app = app();
    register(&app, "sam").await;
    let mut last = StatusCode::OK;
    for _ in 0..11 {
        last = call(Method::POST, "/api/v1/auth/login")
            .json(json!({ "username": "sam", "password": "guessing badly" }))
            .send(&app)
            .await
            .status;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    let blocked = call(Method::POST, "/api/v1/auth/login")
        .json(json!({ "username": "Sam", "password": "goals are good" }))
        .send(&app)
        .await;
    assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS);
    let wait: u64 = blocked.headers[header::RETRY_AFTER]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=900).contains(&wait));
}

#[tokio::test]
async fn rejects_oversized_bodies() {
    let app = app();
    let reply = call(Method::POST, "/api/v1/auth/register")
        .json(json!({ "username": "sam", "password": "x".repeat(20_000) }))
        .send(&app)
        .await;
    assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
}
