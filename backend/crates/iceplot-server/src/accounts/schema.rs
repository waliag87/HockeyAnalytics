//! Versioned schema migrations, tracked with SQLite's `user_version`.

use rusqlite::Connection;

/// Each entry upgrades the schema by one version. Never edit a released entry: add one.
const MIGRATIONS: &[&str] = &[
    r"
    CREATE TABLE users (
        id            INTEGER PRIMARY KEY,
        username      TEXT    NOT NULL UNIQUE COLLATE NOCASE,
        password_hash TEXT    NOT NULL,
        created_at    INTEGER NOT NULL
    ) STRICT;

    CREATE TABLE sessions (
        token_hash BLOB    PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
        created_at INTEGER NOT NULL,
        expires_at INTEGER NOT NULL
    ) STRICT, WITHOUT ROWID;
    CREATE INDEX sessions_by_user ON sessions (user_id);
    CREATE INDEX sessions_by_expiry ON sessions (expires_at);

    CREATE TABLE charts (
        id         INTEGER PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
        kind       TEXT    NOT NULL CHECK (kind IN ('card', 'compare', 'scatter', 'leaderboard')),
        title      TEXT    NOT NULL,
        query      TEXT    NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        UNIQUE (user_id, kind, query)
    ) STRICT;
    CREATE INDEX charts_by_user ON charts (user_id, updated_at DESC);
",
    r"
    -- Version 2: charts saved from the chart builder. SQLite cannot alter a CHECK
    -- constraint, so the table is rebuilt with its rows copied across.
    CREATE TABLE charts_v2 (
        id         INTEGER PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
        kind       TEXT    NOT NULL
                   CHECK (kind IN ('card', 'compare', 'scatter', 'leaderboard', 'builder')),
        title      TEXT    NOT NULL,
        query      TEXT    NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        UNIQUE (user_id, kind, query)
    ) STRICT;
    INSERT INTO charts_v2 (id, user_id, kind, title, query, created_at, updated_at)
        SELECT id, user_id, kind, title, query, created_at, updated_at FROM charts;
    DROP TABLE charts;
    ALTER TABLE charts_v2 RENAME TO charts;
    CREATE INDEX charts_by_user ON charts (user_id, updated_at DESC);
",
    r"
    -- Version 3: Sign in with Google replaces usernames and passwords. An account is
    -- identified by Google's stable subject id (`sub`), never by email, which can
    -- change. Only the subject, email address, display name and creation time are kept.
    --
    -- Password accounts cannot be carried across (nothing links them to a Google
    -- account), and the site was never deployed with them, so they are dropped here
    -- together with their sessions and saved charts.
    DROP TABLE charts;
    DROP TABLE sessions;
    DROP TABLE users;

    -- AUTOINCREMENT: an id is never reused after an account is deleted, so logs and
    -- anything else that names an id keep meaning one person.
    CREATE TABLE users (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        google_sub TEXT    NOT NULL UNIQUE,
        email      TEXT    NOT NULL,
        name       TEXT    NOT NULL,
        created_at INTEGER NOT NULL
    ) STRICT;

    CREATE TABLE sessions (
        token_hash BLOB    PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
        created_at INTEGER NOT NULL,
        expires_at INTEGER NOT NULL
    ) STRICT, WITHOUT ROWID;
    CREATE INDEX sessions_by_user ON sessions (user_id);
    CREATE INDEX sessions_by_expiry ON sessions (expires_at);

    CREATE TABLE charts (
        id         INTEGER PRIMARY KEY,
        user_id    INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
        kind       TEXT    NOT NULL
                   CHECK (kind IN ('card', 'compare', 'scatter', 'leaderboard', 'builder')),
        title      TEXT    NOT NULL,
        query      TEXT    NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL,
        UNIQUE (user_id, kind, query)
    ) STRICT;
    CREATE INDEX charts_by_user ON charts (user_id, updated_at DESC);

    -- Sign-in attempts in flight: one row per visit to Google, keyed by the SHA-256 of
    -- its `state`, holding the ID-token nonce, the PKCE verifier and where to return.
    -- Each row is used at most once and lives about ten minutes.
    CREATE TABLE sign_in_attempts (
        state_hash    BLOB    PRIMARY KEY,
        nonce         TEXT    NOT NULL,
        code_verifier TEXT    NOT NULL,
        return_to     TEXT    NOT NULL,
        expires_at    INTEGER NOT NULL
    ) STRICT, WITHOUT ROWID;
    CREATE INDEX sign_in_attempts_by_expiry ON sign_in_attempts (expires_at);
",
];

pub(super) fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let current = usize::try_from(current).unwrap_or(0);
    for (version, sql) in (1_i64..).zip(MIGRATIONS).skip(current) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_once_and_is_idempotent() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(usize::try_from(version).unwrap(), MIGRATIONS.len());
    }

    fn upgrade_to(conn: &mut Connection, version: usize) {
        for sql in &MIGRATIONS[..version] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", i64::try_from(version).unwrap())
            .unwrap();
    }

    #[test]
    fn version_three_replaces_password_accounts_with_google_accounts() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        upgrade_to(&mut conn, 2);
        conn.execute_batch(
            "INSERT INTO users VALUES (1, 'ann', 'hash', 0);
             INSERT INTO sessions VALUES (x'00', 1, 0, 9999999999);
             INSERT INTO charts VALUES (7, 1, 'builder', 'Old', 'chart=bar', 1, 2);",
        )
        .unwrap();
        migrate(&mut conn).unwrap();

        let left: i64 = conn
            .query_row(
                "SELECT (SELECT count(*) FROM users) + (SELECT count(*) FROM sessions) \
                 + (SELECT count(*) FROM charts)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 0);
        let columns: Vec<String> = conn
            .prepare("SELECT name FROM pragma_table_info('users') ORDER BY cid")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(columns, ["id", "google_sub", "email", "name", "created_at"]);
        conn.execute(
            "INSERT INTO users (google_sub, email, name, created_at) VALUES ('1', 'a@b.c', 'A', 0)",
            [],
        )
        .unwrap();
        // The subject is unique; the email address is not an identity.
        assert!(
            conn.execute(
                "INSERT INTO users (google_sub, email, name, created_at) VALUES ('1', 'x@y.z', 'X', 0)",
                [],
            )
            .is_err()
        );
        conn.execute(
            "INSERT INTO users (google_sub, email, name, created_at) VALUES ('2', 'a@b.c', 'A', 0)",
            [],
        )
        .unwrap();
    }

    #[test]
    fn version_two_keeps_saved_charts_and_allows_builder_charts() {
        let mut conn = Connection::open_in_memory().unwrap();
        upgrade_to(&mut conn, 1);
        conn.execute_batch(
            "INSERT INTO users VALUES (1, 'ann', 'hash', 0);
             INSERT INTO charts VALUES (7, 1, 'scatter', 'Old', 'x=a', 1, 2);",
        )
        .unwrap();
        conn.execute_batch(MIGRATIONS[1]).unwrap();
        let kept: (i64, String) = conn
            .query_row("SELECT id, title FROM charts", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(kept, (7, "Old".to_owned()));
        conn.execute(
            "INSERT INTO charts VALUES (8, 1, 'builder', 'New', 'chart=bar', 3, 3)",
            [],
        )
        .unwrap();
        assert!(
            conn.execute(
                "INSERT INTO charts VALUES (9, 1, 'pie', 'No', 'q', 3, 3)",
                []
            )
            .is_err()
        );
    }
}
