#![allow(clippy::unwrap_used)]

use super::*;

fn accounts() -> Accounts {
    Accounts::open_in_memory(AccountsConfig {
        hash_cost: HashCost::INSECURE_FOR_TESTS,
        ..AccountsConfig::default()
    })
    .unwrap()
}

fn chart(kind: ChartKind, title: &str, query: &str) -> NewChart {
    NewChart {
        kind,
        title: title.into(),
        query: query.into(),
    }
}

#[tokio::test]
async fn registers_signs_in_and_out() {
    let accounts = accounts();
    let (user, token) = accounts
        .register("Sam_Reinhart", "goals are good")
        .await
        .unwrap();
    assert_eq!(user.username, "Sam_Reinhart");
    assert_eq!(
        accounts.session_user(&token).await.unwrap(),
        Some(user.clone())
    );

    // Usernames are matched without regard to case.
    let (again, second) = accounts
        .login("sam_reinhart", "goals are good")
        .await
        .unwrap();
    assert_eq!(again.id, user.id);
    assert_ne!(second, token);

    accounts.logout(&token).await.unwrap();
    assert_eq!(accounts.session_user(&token).await.unwrap(), None);
    assert!(accounts.session_user(&second).await.unwrap().is_some());
}

#[tokio::test]
async fn stores_only_hashes_of_passwords_and_tokens() {
    let accounts = accounts();
    let (_, token) = accounts.register("sam", "goals are good").await.unwrap();
    let conn = lock(&accounts.inner.conn);
    let hash: String = conn
        .query_row("SELECT password_hash FROM users", [], |r| r.get(0))
        .unwrap();
    assert!(hash.starts_with("$argon2id$"), "{hash}");
    assert!(!hash.contains("goals are good"));
    let stored: Vec<u8> = conn
        .query_row("SELECT token_hash FROM sessions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(stored, token.digest());
    assert_ne!(stored, token.as_str().as_bytes());
}

#[tokio::test]
async fn refuses_duplicate_usernames_in_any_case() {
    let accounts = accounts();
    accounts.register("sam", "goals are good").await.unwrap();
    assert!(matches!(
        accounts.register("SAM", "other password").await,
        Err(AccountsError::UsernameTaken)
    ));
}

#[tokio::test]
async fn validates_new_accounts() {
    let accounts = accounts();
    assert!(matches!(
        accounts.register("x", "goals are good").await,
        Err(AccountsError::Invalid(_))
    ));
    assert!(matches!(
        accounts.register("sam", "short").await,
        Err(AccountsError::Invalid(_))
    ));
}

#[tokio::test]
async fn wrong_password_and_unknown_user_fail_the_same_way() {
    let accounts = accounts();
    accounts.register("sam", "goals are good").await.unwrap();
    let wrong = accounts.login("sam", "goals are bad").await.unwrap_err();
    let unknown = accounts
        .login("nobody", "goals are good")
        .await
        .unwrap_err();
    assert!(matches!(wrong, AccountsError::InvalidCredentials));
    assert!(matches!(unknown, AccountsError::InvalidCredentials));
    assert_eq!(wrong.to_string(), unknown.to_string());
}

#[tokio::test]
async fn sessions_expire() {
    let accounts = Accounts::open_in_memory(AccountsConfig {
        session_ttl: Duration::ZERO,
        hash_cost: HashCost::INSECURE_FOR_TESTS,
    })
    .unwrap();
    let (_, token) = accounts.register("sam", "goals are good").await.unwrap();
    assert_eq!(accounts.session_user(&token).await.unwrap(), None);
}

#[tokio::test]
async fn changing_the_password_signs_out_other_sessions() {
    let accounts = accounts();
    let (user, here) = accounts.register("sam", "goals are good").await.unwrap();
    let (_, elsewhere) = accounts.login("sam", "goals are good").await.unwrap();

    assert!(matches!(
        accounts
            .change_password(&user, "not it", "a new password", &here)
            .await,
        Err(AccountsError::WrongPassword)
    ));
    accounts
        .change_password(&user, "goals are good", "a new password", &here)
        .await
        .unwrap();

    assert!(accounts.session_user(&here).await.unwrap().is_some());
    assert!(accounts.session_user(&elsewhere).await.unwrap().is_none());
    assert!(accounts.login("sam", "goals are good").await.is_err());
    assert!(accounts.login("sam", "a new password").await.is_ok());
}

#[tokio::test]
async fn deleting_an_account_removes_everything() {
    let accounts = accounts();
    let (user, token) = accounts.register("sam", "goals are good").await.unwrap();
    accounts
        .save_chart(&user, chart(ChartKind::Card, "Mine", "player=1"))
        .await
        .unwrap();
    assert!(matches!(
        accounts.delete_account(&user, "wrong").await,
        Err(AccountsError::WrongPassword)
    ));
    accounts
        .delete_account(&user, "goals are good")
        .await
        .unwrap();

    assert_eq!(accounts.session_user(&token).await.unwrap(), None);
    let left: i64 = lock(&accounts.inner.conn)
        .query_row(
            "SELECT (SELECT count(*) FROM charts) + (SELECT count(*) FROM sessions)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(left, 0);
    // The name is free again.
    assert!(accounts.register("sam", "goals are good").await.is_ok());
}

#[tokio::test]
async fn saves_lists_renames_and_deletes_charts() {
    let accounts = accounts();
    let (user, _) = accounts.register("sam", "goals are good").await.unwrap();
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
    let accounts = accounts();
    let (user, _) = accounts.register("sam", "goals are good").await.unwrap();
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
    let accounts = accounts();
    let (owner, _) = accounts.register("owner", "goals are good").await.unwrap();
    let (other, _) = accounts.register("other", "goals are good").await.unwrap();
    let (saved, _) = accounts
        .save_chart(&owner, chart(ChartKind::Card, "Mine", "player=1"))
        .await
        .unwrap();

    assert!(accounts.charts(&other).await.unwrap().is_empty());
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
    let accounts = accounts();
    let (user, _) = accounts.register("sam", "goals are good").await.unwrap();
    {
        let conn = lock(&accounts.inner.conn);
        for i in 0..MAX_CHARTS {
            conn.execute(
                "INSERT INTO charts (user_id, kind, title, query, created_at, updated_at) VALUES (?1, 'card', 't', ?2, 0, 0)",
                params![user.id, format!("player={i}")],
            )
            .unwrap();
        }
    }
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
    let accounts = accounts();
    let (user, _) = accounts.register("sam", "goals are good").await.unwrap();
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

#[test]
fn persists_across_reopening_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested/accounts.sqlite3");
    let config = AccountsConfig {
        hash_cost: HashCost::INSECURE_FOR_TESTS,
        ..AccountsConfig::default()
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let first = Accounts::open(&path, config.clone()).unwrap();
        first.register("sam", "goals are good").await.unwrap();
        drop(first);
        let second = Accounts::open(&path, config).unwrap();
        assert!(second.login("sam", "goals are good").await.is_ok());
    });
}
