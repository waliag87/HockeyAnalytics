//! Schema migrations, embedded in the binary and applied in order.
//!
//! A migration is never edited once released: its checksum is recorded when it is
//! applied, and a changed file stops the server instead of leaving the schema in an
//! unknown state. Concurrent servers are serialized by an advisory lock.

use sha2::{Digest, Sha256};

use crate::{Db, DbError};

/// One schema change.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: i32,
    pub name: &'static str,
    pub sql: &'static str,
}

/// Every migration, oldest first. Append; never edit or reorder.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "stats",
        sql: include_str!("../migrations/0001_stats.sql"),
    },
    Migration {
        version: 2,
        name: "accounts",
        sql: include_str!("../migrations/0002_accounts.sql"),
    },
    Migration {
        version: 3,
        name: "backfill",
        sql: include_str!("../migrations/0003_backfill.sql"),
    },
];

/// Arbitrary, fixed key for `pg_advisory_lock`: "iceplot" in ASCII.
const LOCK_KEY: i64 = 0x0069_6365_706c_6f74;

fn checksum(sql: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    Sha256::digest(sql.as_bytes())
        .iter()
        .flat_map(|b| [HEX[usize::from(b >> 4)], HEX[usize::from(b & 0xf)]])
        .map(char::from)
        .collect()
}

/// A digest of every migration: databases built from the same migrations share it.
pub fn fingerprint() -> String {
    let all: String = MIGRATIONS.iter().map(|m| checksum(m.sql)).collect();
    checksum(&all)
}

impl Db {
    /// Brings the schema up to date. Returns the versions applied by this call.
    pub async fn migrate(&self) -> Result<Vec<i32>, DbError> {
        let mut client = self.pool.get().await?;
        client
            .batch_execute(
                "CREATE TABLE IF NOT EXISTS schema_migrations (
                     version    integer PRIMARY KEY,
                     name       text NOT NULL,
                     checksum   text NOT NULL,
                     applied_at timestamptz NOT NULL DEFAULT now()
                 )",
            )
            .await?;
        client
            .execute("SELECT pg_advisory_lock($1)", &[&LOCK_KEY])
            .await?;
        let result = apply(&mut client).await;
        // Release even when applying failed; the session lock would otherwise
        // outlive this call on a pooled connection.
        client
            .execute("SELECT pg_advisory_unlock($1)", &[&LOCK_KEY])
            .await?;
        result
    }
}

async fn apply(client: &mut deadpool_postgres::Object) -> Result<Vec<i32>, DbError> {
    let rows = client
        .query("SELECT version, name, checksum FROM schema_migrations", &[])
        .await?;
    for row in &rows {
        let version: i32 = row.get(0);
        let known = MIGRATIONS.iter().find(|m| m.version == version);
        match known {
            None => return Err(DbError::UnknownMigration(version)),
            Some(m) if checksum(m.sql) != row.get::<_, String>(2) => {
                return Err(DbError::MigrationChanged {
                    version,
                    name: m.name.to_owned(),
                });
            }
            Some(_) => {}
        }
    }
    let mut applied = Vec::new();
    for migration in MIGRATIONS {
        if rows.iter().any(|r| r.get::<_, i32>(0) == migration.version) {
            continue;
        }
        let tx = client.transaction().await?;
        tx.batch_execute(migration.sql).await?;
        tx.execute(
            "INSERT INTO schema_migrations (version, name, checksum) VALUES ($1, $2, $3)",
            &[
                &migration.version,
                &migration.name,
                &checksum(migration.sql),
            ],
        )
        .await?;
        tx.commit().await?;
        tracing::info!(
            version = migration.version,
            name = migration.name,
            "applied migration"
        );
        applied.push(migration.version);
    }
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_are_numbered_in_order_from_one() {
        for (i, m) in MIGRATIONS.iter().enumerate() {
            assert_eq!(usize::try_from(m.version).unwrap(), i + 1, "{}", m.name);
            assert_ne!(m.sql.trim(), "");
        }
    }

    #[test]
    fn checksums_are_stable_hex() {
        assert_eq!(checksum("x"), checksum("x"));
        assert_ne!(checksum("x"), checksum("y"));
        assert_eq!(checksum("x").len(), 64);
        assert_eq!(fingerprint().len(), 64);
    }
}
