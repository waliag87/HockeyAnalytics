#![allow(clippy::unwrap_used)]

use iceplot_db::testing::TestDb;

use super::*;

/// Accounts in a disposable database, which lives as long as the second value.
async fn with_config(config: AccountsConfig) -> (Accounts, TestDb) {
    let test = TestDb::new().await;
    (Accounts::new(test.db.clone(), config), test)
}

async fn accounts() -> (Accounts, TestDb) {
    with_config(AccountsConfig::default()).await
}

/// A direct connection, for checking what is stored.
async fn client(accounts: &Accounts) -> iceplot_db::Client {
    accounts.inner.db.client().await.unwrap()
}

async fn count(accounts: &Accounts, sql: &str) -> i64 {
    client(accounts)
        .await
        .query_one(sql, &[])
        .await
        .unwrap()
        .get(0)
}

fn chart(kind: ChartKind, title: &str, query: &str) -> NewChart {
    NewChart {
        kind,
        title: title.into(),
        query: query.into(),
    }
}

fn google(subject: &str, email: &str, name: &str) -> GoogleIdentity {
    GoogleIdentity {
        subject: subject.into(),
        email: email.into(),
        name: name.into(),
    }
}

/// Signs in as the Google account `subject`, creating it on first use.
async fn sign_in(accounts: &Accounts, subject: &str) -> (User, SessionToken) {
    let (user, _, token) = accounts
        .sign_in_with_google(google(
            subject,
            &format!("{subject}@example.com"),
            "Sam Reinhart",
        ))
        .await
        .unwrap();
    (user, token)
}

fn attempt(return_to: &str) -> SignInAttempt {
    SignInAttempt {
        nonce: "n".repeat(64),
        code_verifier: "v".repeat(43),
        return_to: return_to.into(),
    }
}

#[tokio::test]
async fn creates_an_account_once_per_google_subject_and_signs_in_and_out() {
    let (accounts, _db) = accounts().await;
    let (user, arrival, token) = accounts
        .sign_in_with_google(google("1001", "sam@example.com", "  Sam   Reinhart "))
        .await
        .unwrap();
    assert_eq!(arrival, Arrival::New);
    assert_eq!(
        (user.name.as_str(), user.email.as_str()),
        ("Sam Reinhart", "sam@example.com")
    );
    assert_eq!(
        accounts.session_user(&token).await.unwrap(),
        Some(user.clone())
    );

    let (again, arrival, second) = accounts
        .sign_in_with_google(google("1001", "sam@example.com", "Sam Reinhart"))
        .await
        .unwrap();
    assert_eq!(arrival, Arrival::Returning);
    assert_eq!(again.id, user.id);
    assert_ne!(second, token);

    accounts.logout(&token).await.unwrap();
    assert_eq!(accounts.session_user(&token).await.unwrap(), None);
    assert!(accounts.session_user(&second).await.unwrap().is_some());
}

#[tokio::test]
async fn matches_accounts_by_subject_never_by_email() {
    let (accounts, _db) = accounts().await;
    let (first, _) = sign_in(&accounts, "1001").await;
    // A new address and name on the same Google account update the profile.
    let (renamed, arrival, _) = accounts
        .sign_in_with_google(google("1001", "sam.r@example.org", "Samuel"))
        .await
        .unwrap();
    assert_eq!(arrival, Arrival::Returning);
    assert_eq!(renamed.id, first.id);
    assert_eq!(
        (renamed.email.as_str(), renamed.name.as_str()),
        ("sam.r@example.org", "Samuel")
    );
    // Another Google account that now has the old address is someone else.
    let (other, arrival, _) = accounts
        .sign_in_with_google(google("2002", "1001@example.com", "Someone"))
        .await
        .unwrap();
    assert_eq!(arrival, Arrival::New);
    assert_ne!(other.id, first.id);
}

#[tokio::test]
async fn stores_only_what_it_needs_and_only_hashes_of_tokens() {
    let (accounts, _db) = accounts().await;
    let (_, token) = sign_in(&accounts, "1001").await;
    let client = client(&accounts).await;
    let user = client
        .query_one("SELECT google_sub, email, name FROM users", &[])
        .await
        .unwrap();
    let row: (String, String, String) = (user.get(0), user.get(1), user.get(2));
    assert_eq!(
        row,
        (
            "1001".into(),
            "1001@example.com".into(),
            "Sam Reinhart".into()
        )
    );
    let stored: Vec<u8> = client
        .query_one("SELECT token_hash FROM sessions", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(stored, token.digest());
    assert_ne!(stored, token.as_str().as_bytes());
}

#[tokio::test]
async fn falls_back_to_the_email_address_for_a_missing_name() {
    let (accounts, _db) = accounts().await;
    let (user, _, _) = accounts
        .sign_in_with_google(google("1001", "sam@example.com", " \n "))
        .await
        .unwrap();
    assert_eq!(user.name, "sam@example.com");
}

#[tokio::test]
async fn refuses_unusable_identities() {
    let (accounts, _db) = accounts().await;
    for identity in [
        google("", "sam@example.com", "Sam"),
        google("has space", "sam@example.com", "Sam"),
        google(&"1".repeat(256), "sam@example.com", "Sam"),
        google("1001", "", "Sam"),
    ] {
        assert!(
            matches!(
                accounts.sign_in_with_google(identity.clone()).await,
                Err(AccountsError::Invalid(_))
            ),
            "{identity:?}"
        );
    }
}

#[tokio::test]
async fn sessions_expire() {
    let (accounts, _db) = with_config(AccountsConfig {
        session_ttl: Duration::ZERO,
        ..AccountsConfig::default()
    })
    .await;
    let (_, token) = sign_in(&accounts, "1001").await;
    assert_eq!(accounts.session_user(&token).await.unwrap(), None);
}

#[tokio::test]
async fn sign_in_attempts_are_used_once() {
    let (accounts, _db) = accounts().await;
    accounts
        .save_sign_in_attempt("state-a", attempt("/make?chart=bar"))
        .await
        .unwrap();
    assert_eq!(
        accounts.take_sign_in_attempt("state-b").await.unwrap(),
        None
    );
    assert_eq!(
        accounts.take_sign_in_attempt("state-a").await.unwrap(),
        Some(attempt("/make?chart=bar"))
    );
    assert_eq!(
        accounts.take_sign_in_attempt("state-a").await.unwrap(),
        None
    );
    // Only a hash of the state is stored.
    accounts
        .save_sign_in_attempt("state-c", attempt("/"))
        .await
        .unwrap();
    let stored: Vec<u8> = client(&accounts)
        .await
        .query_one("SELECT state_hash FROM sign_in_attempts", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(stored, sha256("state-c"));
}

#[tokio::test]
async fn sign_in_attempts_expire_and_are_swept() {
    let (accounts, _db) = with_config(AccountsConfig {
        sign_in_ttl: Duration::ZERO,
        ..AccountsConfig::default()
    })
    .await;
    accounts
        .save_sign_in_attempt("old", attempt("/"))
        .await
        .unwrap();
    assert_eq!(accounts.take_sign_in_attempt("old").await.unwrap(), None);
    accounts
        .save_sign_in_attempt("older", attempt("/"))
        .await
        .unwrap();
    accounts
        .save_sign_in_attempt("newest", attempt("/"))
        .await
        .unwrap();
    let left = count(&accounts, "SELECT count(*) FROM sign_in_attempts").await;
    assert_eq!(left, 1);
}

#[test]
fn attempts_keep_their_secrets_out_of_logs() {
    let shown = format!("{:?}", attempt("/my-charts"));
    assert!(shown.contains("/my-charts"), "{shown}");
    assert!(
        !shown.contains("nnnn") && !shown.contains("vvvv"),
        "{shown}"
    );
}

#[tokio::test]
async fn deleting_an_account_removes_everything() {
    let (accounts, _db) = accounts().await;
    let (user, token) = sign_in(&accounts, "1001").await;
    accounts
        .save_chart(&user, chart(ChartKind::Card, "Mine", "player=1"))
        .await
        .unwrap();
    accounts.delete_account(&user).await.unwrap();

    assert_eq!(accounts.session_user(&token).await.unwrap(), None);
    let left = count(
        &accounts,
        "SELECT (SELECT count(*) FROM charts) + (SELECT count(*) FROM sessions) \
         + (SELECT count(*) FROM users)",
    )
    .await;
    assert_eq!(left, 0);
    // Signing in again starts a fresh, empty account.
    let (fresh, _) = sign_in(&accounts, "1001").await;
    assert_ne!(fresh.id, user.id);
    assert_eq!(accounts.charts(&fresh).await.unwrap(), Vec::new());
}

#[tokio::test]
async fn saves_lists_renames_and_deletes_charts() {
    let (accounts, _db) = accounts().await;
    let (user, _) = sign_in(&accounts, "1001").await;
    let (first, outcome) = accounts
        .save_chart(
            &user,
            chart(ChartKind::Scatter, "  xG vs goals ", "x=ixg&y=goals"),
        )
        .await
        .unwrap();
    assert_eq!(outcome, Saved::Created);
    assert_eq!(first.title, "xG vs goals");
    let (second, _) = accounts
        .save_chart(&user, chart(ChartKind::Card, "Card", "player=1"))
        .await
        .unwrap();

    let ids: Vec<i64> = accounts
        .charts(&user)
        .await
        .unwrap()
        .iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(ids, vec![second.id, first.id]);

    let renamed = accounts
        .rename_chart(&user, first.id, "Shooters")
        .await
        .unwrap();
    assert_eq!(renamed.title, "Shooters");
    assert_eq!(renamed.query, "x=ixg&y=goals");

    accounts.delete_chart(&user, first.id).await.unwrap();
    assert!(matches!(
        accounts.delete_chart(&user, first.id).await,
        Err(AccountsError::ChartNotFound)
    ));
    assert_eq!(accounts.charts(&user).await.unwrap().len(), 1);
}

#[tokio::test]
async fn saving_the_same_settings_again_updates_instead_of_duplicating() {
    let (accounts, _db) = accounts().await;
    let (user, _) = sign_in(&accounts, "1001").await;
    let (a, _) = accounts
        .save_chart(&user, chart(ChartKind::Card, "One", "player=1"))
        .await
        .unwrap();
    let (b, outcome) = accounts
        .save_chart(&user, chart(ChartKind::Card, "Two", "player=1"))
        .await
        .unwrap();
    assert_eq!(outcome, Saved::Updated);
    assert_eq!((a.id, b.title.as_str()), (b.id, "Two"));
    // Same query in another studio is a different chart.
    let (_, other) = accounts
        .save_chart(&user, chart(ChartKind::Compare, "Two", "player=1"))
        .await
        .unwrap();
    assert_eq!(other, Saved::Created);
}

#[tokio::test]
async fn charts_are_private_to_their_owner() {
    let (accounts, _db) = accounts().await;
    let (owner, _) = sign_in(&accounts, "1001").await;
    let (other, _) = sign_in(&accounts, "2002").await;
    let (saved, _) = accounts
        .save_chart(&owner, chart(ChartKind::Card, "Mine", "player=1"))
        .await
        .unwrap();

    assert_eq!(accounts.charts(&other).await.unwrap(), Vec::new());
    assert!(matches!(
        accounts.rename_chart(&other, saved.id, "Stolen").await,
        Err(AccountsError::ChartNotFound)
    ));
    assert!(matches!(
        accounts.delete_chart(&other, saved.id).await,
        Err(AccountsError::ChartNotFound)
    ));
    assert_eq!(accounts.charts(&owner).await.unwrap()[0].title, "Mine");
}

#[tokio::test]
async fn caps_the_number_of_charts() {
    let (accounts, _db) = accounts().await;
    let (user, _) = sign_in(&accounts, "1001").await;
    client(&accounts)
        .await
        .execute(
            "INSERT INTO charts (user_id, kind, title, query)
             SELECT $1::int8, 'card', 't', 'player=' || i FROM generate_series(0, $2::int4 - 1) i",
            &[&user.id, &i32::try_from(MAX_CHARTS).unwrap()],
        )
        .await
        .unwrap();
    assert!(matches!(
        accounts
            .save_chart(&user, chart(ChartKind::Card, "One more", "player=x"))
            .await,
        Err(AccountsError::ChartLimit)
    ));
    // Re-saving an existing chart is still allowed at the cap.
    assert!(
        accounts
            .save_chart(&user, chart(ChartKind::Card, "Again", "player=0"))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn rejects_invalid_chart_fields() {
    let (accounts, _db) = accounts().await;
    let (user, _) = sign_in(&accounts, "1001").await;
    assert!(matches!(
        accounts
            .save_chart(&user, chart(ChartKind::Card, "", "a=1"))
            .await,
        Err(AccountsError::Invalid(_))
    ));
    assert!(matches!(
        accounts
            .save_chart(&user, chart(ChartKind::Card, "t", "a b"))
            .await,
        Err(AccountsError::Invalid(_))
    ));
}

#[test]
fn tokens_are_random_well_formed_and_redacted() {
    let a = SessionToken::generate().unwrap();
    let b = SessionToken::generate().unwrap();
    assert_ne!(a, b);
    assert_eq!(SessionToken::parse(a.as_str()), Some(a.clone()));
    assert_eq!(format!("{a:?}"), "SessionToken(…)");
    for junk in ["", "abc", &"G".repeat(64), &"A".repeat(64), &"a".repeat(65)] {
        assert_eq!(SessionToken::parse(junk), None, "{junk}");
    }
}

#[tokio::test]
async fn sessions_outlive_the_server_that_started_them() {
    let (first, test) = accounts().await;
    let (user, token) = sign_in(&first, "1001").await;
    drop(first);
    let second = Accounts::new(test.db.clone(), AccountsConfig::default());
    assert_eq!(second.session_user(&token).await.unwrap(), Some(user));
}
