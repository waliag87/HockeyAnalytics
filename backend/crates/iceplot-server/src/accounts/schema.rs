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

    #[test]
    fn version_two_keeps_saved_charts_and_allows_builder_charts() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRATIONS[0]).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute_batch(
            "INSERT INTO users VALUES (1, 'ann', 'hash', 0);
             INSERT INTO charts VALUES (7, 1, 'scatter', 'Old', 'x=a', 1, 2);",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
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
