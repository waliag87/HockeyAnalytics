#![allow(clippy::unwrap_used)]
//! Accounts and saved charts through the full router: sessions, CSRF defence,
//! privacy between accounts and response headers. Sessions are seeded through the
//! database here; `google_sign_in.rs` covers how people actually sign in.

mod support;

use axum::http::{Method, StatusCode, header};
use pretty_assertions::assert_eq;
use serde_json::json;
use support::{SESSION as COOKIE, app, call, session_for};

#[tokio::test]
async fn me_shows_the_signed_in_account_and_nothing_more() {
    let (app, accounts, _db) = app().await;
    let session = session_for(&accounts, "1001").await;
    let me = call(Method::GET, "/api/v1/auth/me")
        .cookie(&session)
        .send(&app)
        .await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        me.body,
        json!({ "id": me.body["id"], "name": "Fan 1001", "email": "1001@example.com" })
    );
    assert!(me.body["id"].is_i64());
}

#[tokio::test]
async fn signs_out() {
    let (app, accounts, _db) = app().await;
    let session = session_for(&accounts, "1001").await;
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
    assert_eq!(me.headers[header::CONTENT_TYPE], "application/problem+json");

    // Signing out twice is harmless.
    let again = call(Method::POST, "/api/v1/auth/logout").send(&app).await;
    assert_eq!(again.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn the_password_routes_are_gone() {
    let (app, accounts, _db) = app().await;
    let session = session_for(&accounts, "1001").await;
    let body = json!({ "username": "sam", "password": "goals are good" });
    for (verb, uri) in [
        (Method::POST, "/api/v1/auth/register"),
        (Method::POST, "/api/v1/auth/login"),
        (Method::PUT, "/api/v1/auth/password"),
    ] {
        let reply = call(verb.clone(), uri)
            .cookie(&session)
            .json(body.clone())
            .send(&app)
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{verb} {uri}");
    }
    let reply = call(Method::POST, "/api/v1/auth/me")
        .cookie(&session)
        .json(body)
        .send(&app)
        .await;
    assert_eq!(reply.status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn requires_json_bodies() {
    let (app, accounts, _db) = app().await;
    let session = session_for(&accounts, "1001").await;
    let form = call(Method::POST, "/api/v1/charts")
        .cookie(&session)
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
    let (app, accounts, _db) = app().await;
    let session = session_for(&accounts, "1001").await;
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
    let (app, _, _db) = app().await;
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
    let (app, accounts, _db) = app().await;
    let session = session_for(&accounts, "1001").await;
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
    let (app, accounts, _db) = app().await;
    let session = session_for(&accounts, "1001").await;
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
    let (app, accounts, _db) = app().await;
    let anonymous = call(Method::GET, "/api/v1/charts").send(&app).await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
    let forged = call(Method::GET, "/api/v1/charts")
        .cookie(&format!("{COOKIE}={}", "a".repeat(64)))
        .send(&app)
        .await;
    assert_eq!(forged.status, StatusCode::UNAUTHORIZED);
    // The insecure cookie name is ignored when cookies are secure.
    let owner = session_for(&accounts, "1001").await;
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
    let other = session_for(&accounts, "2002").await;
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
async fn deletes_the_account_with_its_charts_and_sessions() {
    let (app, accounts, _db) = app().await;
    let session = session_for(&accounts, "1001").await;
    let elsewhere = session_for(&accounts, "1001").await;
    call(Method::POST, "/api/v1/charts")
        .cookie(&session)
        .json(json!({ "kind": "card", "title": "Mine", "query": "player=1" }))
        .send(&app)
        .await;
    let deleted = call(Method::DELETE, "/api/v1/auth/me")
        .cookie(&session)
        .send(&app)
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert!(
        deleted.headers[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    for cookie in [&session, &elsewhere] {
        let me = call(Method::GET, "/api/v1/auth/me")
            .cookie(cookie)
            .send(&app)
            .await;
        assert_eq!(me.status, StatusCode::UNAUTHORIZED);
    }
    // Signing in with the same Google account later starts afresh.
    let fresh = session_for(&accounts, "1001").await;
    let list = call(Method::GET, "/api/v1/charts")
        .cookie(&fresh)
        .send(&app)
        .await;
    assert_eq!(list.body["charts"], json!([]));
    // Deleting needs a session.
    let anonymous = call(Method::DELETE, "/api/v1/auth/me").send(&app).await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rejects_oversized_bodies() {
    let (app, accounts, _db) = app().await;
    let session = session_for(&accounts, "1001").await;
    let reply = call(Method::POST, "/api/v1/charts")
        .cookie(&session)
        .json(json!({ "kind": "card", "title": "x".repeat(20_000), "query": "" }))
        .send(&app)
        .await;
    assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
}
