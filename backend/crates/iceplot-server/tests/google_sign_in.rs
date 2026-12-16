#![allow(clippy::unwrap_used)]
//! Sign in with Google through the full router, against a fake Google: the redirect
//! out, the callback, every way the callback can fail, and the session it starts.

mod support;

use axum::http::{Method, StatusCode, header};
use iceplot_db::testing::TestDb;
use pretty_assertions::assert_eq;
use serde_json::json;
use support::{
    ATTEMPT, FakeGoogle, KEYS, SESSION, app, app_with_google, assert_bounced, call, claims,
    come_back, now, sign_in, sign_in_with, start,
};
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

async fn setup() -> (FakeGoogle, axum::Router, TestDb) {
    let google = FakeGoogle::start(&[&KEYS[0]]).await;
    let (app, _, db) = app_with_google(&google, 1000).await;
    (google, app, db)
}

#[tokio::test]
async fn start_sends_the_browser_to_google_with_pkce_and_binds_the_attempt() {
    let (_google, app, _db) = setup().await;
    let started = start(&app, Some("/make?chart=bar")).await;
    let location = started.reply.location();
    assert!(
        location.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"),
        "{location}"
    );
    for (name, value) in [
        ("client_id", support::CLIENT_ID),
        ("redirect_uri", support::REDIRECT_URI),
        ("response_type", "code"),
        ("scope", "openid email profile"),
        ("prompt", "select_account"),
        ("code_challenge_method", "S256"),
    ] {
        assert_eq!(started.query[name], value, "{name}");
    }
    assert_eq!(started.state().len(), 64);
    assert_eq!(started.nonce().len(), 64);
    assert_ne!(started.state(), started.nonce());
    assert_eq!(started.code_challenge().len(), 43);
    assert!(!location.contains("secret"));

    let set = started.reply.set_cookie(ATTEMPT).unwrap();
    assert_eq!(
        set,
        format!(
            "{ATTEMPT}={}; Path=/; Max-Age=600; HttpOnly; SameSite=Lax; Secure",
            started.state()
        )
    );
    assert_eq!(started.reply.headers[header::CACHE_CONTROL], "no-store");

    // Each attempt is fresh.
    let again = start(&app, None).await;
    assert_ne!(again.state(), started.state());
    assert_ne!(again.code_challenge(), started.code_challenge());
}

#[tokio::test]
async fn signs_in_a_new_account_and_returns_to_the_page_that_asked() {
    let (google, app, _db) = setup().await;
    let reply = sign_in_with(
        &app,
        &google,
        Some("/make?chart=bar&metric=goals"),
        &KEYS[0],
        |n| claims("110169484474386276334", n),
    )
    .await;
    assert_eq!(reply.status, StatusCode::FOUND);
    assert_eq!(reply.location(), "/make?chart=bar&metric=goals");
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");

    let set = reply.set_cookie(SESSION).unwrap();
    for attribute in [
        "Path=/",
        "HttpOnly",
        "SameSite=Lax",
        "Secure",
        "Max-Age=3600",
    ] {
        assert!(set.contains(attribute), "{attribute} missing from {set}");
    }
    assert!(
        reply
            .set_cookie(ATTEMPT)
            .is_some_and(|c| c.contains("Max-Age=0"))
    );

    let me = call(Method::GET, "/api/v1/auth/me")
        .cookie(&reply.cookie(SESSION).unwrap())
        .send(&app)
        .await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(
        me.body,
        json!({
            "id": me.body["id"],
            "name": "Sam Reinhart",
            "email": "110169484474386276334@gmail.example",
        })
    );
    assert!(me.body["id"].is_i64());
}

#[tokio::test]
async fn a_returning_account_is_found_by_subject_and_its_profile_refreshed() {
    let (google, app, _db) = setup().await;
    let first = sign_in(&app, &google, "1001").await;
    let before = call(Method::GET, "/api/v1/auth/me")
        .cookie(&first)
        .send(&app)
        .await
        .body;

    let reply = sign_in_with(&app, &google, None, &KEYS[0], |nonce| {
        let mut c = claims("1001", nonce);
        c["email"] = json!("new.address@example.org");
        c["name"] = json!("Samuel Reinhart");
        c
    })
    .await;
    let second = reply.cookie(SESSION).unwrap();
    assert_ne!(second, first);
    let after = call(Method::GET, "/api/v1/auth/me")
        .cookie(&second)
        .send(&app)
        .await
        .body;
    assert_eq!(after["id"], before["id"]);
    assert_eq!(after["email"], "new.address@example.org");
    assert_eq!(after["name"], "Samuel Reinhart");

    // A different Google account using the first account's old address is someone else.
    let reply = sign_in_with(&app, &google, None, &KEYS[0], |nonce| {
        let mut c = claims("2002", nonce);
        c["email"] = json!("1001@gmail.example");
        c
    })
    .await;
    let other = call(Method::GET, "/api/v1/auth/me")
        .cookie(&reply.cookie(SESSION).unwrap())
        .send(&app)
        .await
        .body;
    assert_ne!(other["id"], before["id"]);
}

#[tokio::test]
async fn signing_in_again_replaces_the_browsers_old_session() {
    let (google, app, _db) = setup().await;
    let old = sign_in(&app, &google, "1001").await;
    let started = start(&app, None).await;
    let token = KEYS[0].sign(&claims("2002", started.nonce()));
    let code = google.issue_code(started.code_challenge(), token).await;
    let uri = format!(
        "/api/v1/auth/google/callback?state={}&code={code}",
        started.state()
    );
    let reply = call(Method::GET, &uri)
        .cookie(&old)
        .cookie(&started.cookie)
        .navigation()
        .send(&app)
        .await;
    let new = reply.cookie(SESSION).unwrap();
    assert_ne!(new, old);
    let status = |cookie: String| {
        let app = app.clone();
        async move {
            call(Method::GET, "/api/v1/auth/me")
                .cookie(&cookie)
                .send(&app)
                .await
                .status
        }
    };
    assert_eq!(status(old).await, StatusCode::UNAUTHORIZED);
    assert_eq!(status(new).await, StatusCode::OK);
}

#[tokio::test]
async fn saved_charts_work_after_signing_in() {
    let (google, app, _db) = setup().await;
    let session = sign_in(&app, &google, "1001").await;
    let saved = call(Method::POST, "/api/v1/charts")
        .cookie(&session)
        .header("sec-fetch-site", "same-origin")
        .json(json!({ "kind": "builder", "title": "Goals", "query": "chart=bar" }))
        .send(&app)
        .await;
    assert_eq!(saved.status, StatusCode::CREATED);
    // Signing in again later finds the same charts.
    let again = sign_in(&app, &google, "1001").await;
    let list = call(Method::GET, "/api/v1/charts")
        .cookie(&again)
        .send(&app)
        .await;
    assert_eq!(list.body["charts"][0]["title"], "Goals");
}

#[tokio::test]
async fn accepts_both_forms_of_googles_issuer() {
    let (google, app, _db) = setup().await;
    for issuer in ["accounts.google.com", "https://accounts.google.com"] {
        let reply = sign_in_with(&app, &google, None, &KEYS[0], |nonce| {
            let mut c = claims("1001", nonce);
            c["iss"] = json!(issuer);
            c
        })
        .await;
        assert!(reply.cookie(SESSION).is_some(), "{issuer}");
    }
}

#[tokio::test]
async fn a_callback_cannot_be_replayed() {
    let (google, app, _db) = setup().await;
    let started = start(&app, None).await;
    let token = KEYS[0].sign(&claims("1001", started.nonce()));
    let code = google.issue_code(started.code_challenge(), token).await;
    let first = come_back(&app, &started, &code).await;
    assert!(first.cookie(SESSION).is_some());
    let replay = come_back(&app, &started, &code).await;
    assert_bounced(&replay, "failed");
}

#[tokio::test]
async fn refuses_a_state_this_server_never_issued() {
    let (google, app, _db) = setup().await;
    let forged = "f".repeat(64);
    let reply = call(
        Method::GET,
        &format!("/api/v1/auth/google/callback?state={forged}&code=anything"),
    )
    .cookie(&format!("{ATTEMPT}={forged}"))
    .navigation()
    .send(&app)
    .await;
    assert_bounced(&reply, "failed");
    assert_eq!(reply.location(), "/sign-in?error=failed");
    // Nothing was sent to Google.
    assert!(google.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn refuses_a_callback_without_the_browsers_attempt_cookie() {
    let (google, app, _db) = setup().await;
    let started = start(&app, None).await;
    let token = KEYS[0].sign(&claims("1001", started.nonce()));
    let code = google.issue_code(started.code_challenge(), token).await;
    let uri = format!(
        "/api/v1/auth/google/callback?state={}&code={code}",
        started.state()
    );
    let reply = call(Method::GET, &uri).navigation().send(&app).await;
    assert_bounced(&reply, "failed");
}

#[tokio::test]
async fn refuses_a_callback_started_in_another_browser() {
    // Login CSRF: someone starts signing in, then gets a victim's browser to finish it.
    let (google, app, _db) = setup().await;
    let attacker = start(&app, None).await;
    let victim = start(&app, None).await;
    let token = KEYS[0].sign(&claims("evil", attacker.nonce()));
    let code = google.issue_code(attacker.code_challenge(), token).await;
    let uri = format!(
        "/api/v1/auth/google/callback?state={}&code={code}",
        attacker.state()
    );
    let reply = call(Method::GET, &uri)
        .cookie(&victim.cookie)
        .navigation()
        .send(&app)
        .await;
    assert_bounced(&reply, "failed");
}

/// Signs in with claims changed by `change`, expecting the sign-in to fail.
async fn refused(change: impl FnOnce(&mut serde_json::Value)) {
    let (google, app, _db) = setup().await;
    let reply = sign_in_with(&app, &google, Some("/my-charts"), &KEYS[0], |nonce| {
        let mut c = claims("1001", nonce);
        change(&mut c);
        c
    })
    .await;
    assert_bounced(&reply, "failed");
    assert_eq!(reply.location(), "/sign-in?error=failed&next=%2Fmy-charts");
}

#[tokio::test]
async fn refuses_a_token_for_another_client() {
    refused(|c| c["aud"] = json!("someone-else.apps.googleusercontent.com")).await;
    refused(|c| c["azp"] = json!("someone-else.apps.googleusercontent.com")).await;
}

#[tokio::test]
async fn refuses_a_token_from_another_issuer() {
    refused(|c| c["iss"] = json!("https://accounts.google.evil.example")).await;
}

#[tokio::test]
async fn refuses_an_expired_token() {
    refused(|c| {
        c["iat"] = json!(now() - 7200);
        c["exp"] = json!(now() - 3600);
    })
    .await;
}

#[tokio::test]
async fn refuses_a_token_for_another_attempt() {
    refused(|c| c["nonce"] = json!("a".repeat(64))).await;
    refused(|c| {
        c.as_object_mut().unwrap().remove("nonce");
    })
    .await;
}

#[tokio::test]
async fn refuses_an_unverified_or_missing_email_address() {
    refused(|c| c["email_verified"] = json!(false)).await;
    refused(|c| {
        c.as_object_mut().unwrap().remove("email_verified");
    })
    .await;
    refused(|c| {
        c.as_object_mut().unwrap().remove("email");
    })
    .await;
}

#[tokio::test]
async fn refuses_a_token_without_a_subject() {
    refused(|c| {
        c.as_object_mut().unwrap().remove("sub");
    })
    .await;
}

#[tokio::test]
async fn refetches_signing_keys_for_an_unknown_key_id_and_caches_them() {
    let (google, app, _db) = setup().await;
    sign_in(&app, &google, "1001").await;
    assert_eq!(google.key_fetches().await, 1);
    sign_in(&app, &google, "1001").await;
    assert_eq!(google.key_fetches().await, 1, "keys are cached");

    // Google rotates to a new key.
    google.publish(&[&KEYS[0], &KEYS[1]]);
    let reply = sign_in_with(&app, &google, None, &KEYS[1], |n| claims("1001", n)).await;
    assert!(reply.cookie(SESSION).is_some(), "{:?}", reply.location());
    assert_eq!(google.key_fetches().await, 2);
}

#[tokio::test]
async fn refuses_tokens_signed_by_keys_google_does_not_publish() {
    let (google, app, _db) = setup().await;
    // An unpublished key, even after looking again.
    let reply = sign_in_with(&app, &google, None, &KEYS[1], |n| claims("1001", n)).await;
    assert_bounced(&reply, "failed");
    // A published key id on a token signed by another key.
    let started = start(&app, None).await;
    let token = KEYS[1].sign_as(&KEYS[0].kid, &claims("1001", started.nonce()));
    let code = google.issue_code(started.code_challenge(), token).await;
    assert_bounced(&come_back(&app, &started, &code).await, "failed");
}

#[tokio::test]
async fn refuses_an_exchange_google_refuses() {
    let (_google, app, _db) = setup().await;
    // No code was issued, so the fake Google answers `invalid_grant`.
    let started = start(&app, Some("/account")).await;
    let reply = come_back(&app, &started, "never-issued").await;
    assert_bounced(&reply, "failed");
}

#[tokio::test]
async fn reports_google_being_unreachable() {
    let (google, app, _db) = setup().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&google.server)
        .await;
    let started = start(&app, None).await;
    assert_bounced(&come_back(&app, &started, "any").await, "unavailable");
}

#[tokio::test]
async fn returns_to_the_sign_in_page_when_the_person_cancels() {
    let (google, app, _db) = setup().await;
    let started = start(&app, Some("/make?chart=scatter")).await;
    let uri = format!(
        "/api/v1/auth/google/callback?error=access_denied&state={}",
        started.state()
    );
    let reply = call(Method::GET, &uri)
        .cookie(&started.cookie)
        .navigation()
        .send(&app)
        .await;
    assert_bounced(&reply, "cancelled");
    assert_eq!(
        reply.location(),
        "/sign-in?error=cancelled&next=%2Fmake%3Fchart%3Dscatter"
    );
    // The attempt is used up.
    let token = KEYS[0].sign(&claims("1001", started.nonce()));
    let code = google.issue_code(started.code_challenge(), token).await;
    assert_bounced(&come_back(&app, &started, &code).await, "failed");

    // Other errors from Google read as failures.
    let started = start(&app, None).await;
    let uri = format!(
        "/api/v1/auth/google/callback?error=server_error&state={}",
        started.state()
    );
    let reply = call(Method::GET, &uri)
        .cookie(&started.cookie)
        .navigation()
        .send(&app)
        .await;
    assert_bounced(&reply, "failed");
}

#[tokio::test]
async fn never_returns_to_another_site() {
    let (google, app, _db) = setup().await;
    for target in [
        "//evil.example/steal",
        "/\\evil.example",
        "https://evil.example/",
        "javascript:alert(1)",
        "evil.example",
        "/%0d%0aSet-Cookie:x=y",
        "",
    ] {
        let reply =
            sign_in_with(&app, &google, Some(target), &KEYS[0], |n| claims("1001", n)).await;
        let expected = if target == "/%0d%0aSet-Cookie:x=y" {
            // Still encoded, so a harmless path on this site.
            target
        } else {
            "/"
        };
        assert_eq!(reply.location(), expected, "{target}");
    }
    // A raw line break in the parameter is refused too.
    let reply = sign_in_with(
        &app,
        &google,
        Some("/a\r\nSet-Cookie: x=y"),
        &KEYS[0],
        |n| claims("1001", n),
    )
    .await;
    assert_eq!(reply.location(), "/");
}

#[tokio::test]
async fn the_callback_from_google_passes_the_cross_site_check_but_writes_do_not() {
    let (google, app, _db) = setup().await;
    // `come_back` sends `Sec-Fetch-Site: cross-site`, as a redirect from Google does.
    let session = sign_in(&app, &google, "1001").await;
    let forged = call(Method::DELETE, "/api/v1/auth/me")
        .cookie(&session)
        .header("sec-fetch-site", "cross-site")
        .send(&app)
        .await;
    assert_eq!(forged.status, StatusCode::FORBIDDEN);
    let logout = call(Method::POST, "/api/v1/auth/logout")
        .cookie(&session)
        .header("origin", "https://evil.example")
        .header("host", "iceplot.example")
        .send(&app)
        .await;
    assert_eq!(logout.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn limits_sign_in_attempts_per_address() {
    let google = FakeGoogle::start(&[&KEYS[0]]).await;
    let (app, _, _db) = app_with_google(&google, 2).await;
    start(&app, None).await;
    start(&app, None).await;
    let limited = call(Method::GET, "/api/v1/auth/google/start?return_to=/account")
        .navigation()
        .send(&app)
        .await;
    assert_eq!(limited.status, StatusCode::FOUND);
    assert_eq!(limited.location(), "/sign-in?error=limited&next=%2Faccount");
    let api = call(Method::GET, "/api/v1/auth/google/start")
        .send(&app)
        .await;
    assert_eq!(api.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(api.headers.contains_key(header::RETRY_AFTER));
}

#[tokio::test]
async fn api_clients_get_problem_documents_instead_of_redirects() {
    let (_google, app, _db) = setup().await;
    let reply = call(Method::GET, "/api/v1/auth/google/callback?state=x&code=y")
        .send(&app)
        .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        reply.headers[header::CONTENT_TYPE],
        "application/problem+json"
    );
}

#[tokio::test]
async fn without_google_configured_sign_in_is_unavailable_but_the_rest_works() {
    let (app, accounts, _db) = app().await;
    for uri in [
        "/api/v1/auth/google/start?return_to=/my-charts",
        "/api/v1/auth/google/callback?state=a&code=b",
    ] {
        let api = call(Method::GET, uri).send(&app).await;
        assert_eq!(api.status, StatusCode::SERVICE_UNAVAILABLE, "{uri}");
        assert_eq!(
            api.headers[header::CONTENT_TYPE],
            "application/problem+json"
        );
        assert_eq!(api.body["title"], "Service unavailable");
        assert!(
            api.body["detail"]
                .as_str()
                .unwrap()
                .contains("ICEPLOT_GOOGLE_CLIENT_ID"),
            "{}",
            api.body
        );
        let browser = call(Method::GET, uri).navigation().send(&app).await;
        assert_eq!(browser.status, StatusCode::FOUND);
        assert!(
            browser.location().starts_with("/sign-in?error=unavailable"),
            "{}",
            browser.location()
        );
    }
    assert_eq!(
        call(Method::GET, "/api/v1/auth/me").send(&app).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(Method::GET, "/api/health").send(&app).await.status,
        StatusCode::OK
    );
    // Sessions that exist keep working.
    let session = support::session_for(&accounts, "1001").await;
    let charts = call(Method::GET, "/api/v1/charts")
        .cookie(&session)
        .send(&app)
        .await;
    assert_eq!(charts.status, StatusCode::OK);
}
