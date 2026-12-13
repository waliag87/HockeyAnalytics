//! User accounts, sign-in sessions and saved charts, kept in SQLite.
//!
//! * Passwords are hashed with Argon2id (OWASP's recommended parameters by default)
//!   on a blocking thread, never while the database is locked.
//! * A session is a random 256-bit token held by the browser in an `HttpOnly` cookie;
//!   the database keeps only its SHA-256, so a leaked database cannot sign anyone in.
//! * Signing in with an unknown username still runs a full hash, so response times do
//!   not reveal which usernames exist.
//! * Every saved-chart query is scoped to its owner: another account's chart behaves
//!   exactly like one that does not exist.

mod limiter;
mod schema;
pub mod validate;

use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::{Algorithm, Argon2, Params, Version};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, ErrorCode, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

pub use limiter::RateLimiter;

/// Most charts one account may keep.
pub const MAX_CHARTS: usize = 500;

#[derive(Debug, Error)]
pub enum AccountsError {
    #[error("{0}")]
    Invalid(String),
    #[error("That username is taken. Try another.")]
    UsernameTaken,
    #[error("The username or password is incorrect.")]
    InvalidCredentials,
    #[error("Your current password is incorrect.")]
    WrongPassword,
    #[error("That chart was not found in your saved charts.")]
    ChartNotFound,
    #[error(
        "You have {MAX_CHARTS} saved charts, the most an account can keep. Delete some to save more."
    )]
    ChartLimit,
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("password hashing failed: {0}")]
    Hash(String),
    #[error("randomness unavailable: {0}")]
    Random(String),
    #[error("background task failed: {0}")]
    Task(String),
}

/// Argon2id cost. The default follows OWASP's Password Storage Cheat Sheet
/// (19 MiB, 2 passes, 1 lane).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HashCost {
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl Default for HashCost {
    fn default() -> Self {
        Self {
            memory_kib: Params::DEFAULT_M_COST,
            iterations: Params::DEFAULT_T_COST,
            parallelism: Params::DEFAULT_P_COST,
        }
    }
}

impl HashCost {
    /// The cheapest legal cost. For tests only: it offers no protection.
    pub const INSECURE_FOR_TESTS: Self = Self {
        memory_kib: 8,
        iterations: 1,
        parallelism: 1,
    };
}

#[derive(Debug, Clone)]
pub struct AccountsConfig {
    pub session_ttl: Duration,
    pub hash_cost: HashCost,
}

impl Default for AccountsConfig {
    fn default() -> Self {
        Self {
            session_ttl: Duration::from_secs(30 * 24 * 3600),
            hash_cost: HashCost::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    #[serde(skip)]
    pub id: i64,
    pub username: String,
    pub created_at: DateTime<Utc>,
}

/// The secret a browser holds to stay signed in. Its `Debug` output is redacted.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionToken(String);

impl SessionToken {
    const BYTES: usize = 32;

    fn generate() -> Result<Self, AccountsError> {
        let mut bytes = [0u8; Self::BYTES];
        getrandom::fill(&mut bytes).map_err(|e| AccountsError::Random(e.to_string()))?;
        Ok(Self(hex(&bytes)))
    }

    /// Accepts only well-formed tokens, so junk cookies never reach the database.
    pub fn parse(raw: &str) -> Option<Self> {
        (raw.len() == Self::BYTES * 2
            && raw.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .then(|| Self(raw.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn digest(&self) -> Vec<u8> {
        Sha256::digest(self.0.as_bytes()).to_vec()
    }
}

impl fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken(…)")
    }
}

fn hex(bytes: &[u8]) -> String {
    use fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            // Writing to a String cannot fail.
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// The tools a saved chart can reopen in: the chart builder and the four studios.
/// Scatter and leaderboard charts saved before the builder still open, redirected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChartKind {
    Card,
    Compare,
    Scatter,
    Leaderboard,
    Builder,
}

impl ChartKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::Compare => "compare",
            Self::Scatter => "scatter",
            Self::Leaderboard => "leaderboard",
            Self::Builder => "builder",
        }
    }

    fn parse(raw: &str) -> Option<Self> {
        [
            Self::Card,
            Self::Compare,
            Self::Scatter,
            Self::Leaderboard,
            Self::Builder,
        ]
        .into_iter()
        .find(|k| k.as_str() == raw)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedChart {
    pub id: i64,
    pub kind: ChartKind,
    pub title: String,
    /// The studio URL's query string, without the leading `?`.
    pub query: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NewChart {
    pub kind: ChartKind,
    pub title: String,
    pub query: String,
}

/// Whether a save added a chart or refreshed one already saved with the same settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    Created,
    Updated,
}

struct Inner {
    conn: Mutex<Connection>,
    argon2: Argon2<'static>,
    /// A real hash of a random password, verified against when a username is unknown.
    decoy_hash: String,
    config: AccountsConfig,
}

#[derive(Clone)]
pub struct Accounts {
    inner: Arc<Inner>,
}

impl fmt::Debug for Accounts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Accounts")
            .field("config", &self.inner.config)
            .finish_non_exhaustive()
    }
}

fn now() -> i64 {
    Utc::now().timestamp()
}

fn time(seconds: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(seconds, 0).unwrap_or_default()
}

/// Runs CPU-heavy or blocking work off the async runtime.
async fn blocking<T, F>(work: F) -> Result<T, AccountsError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, AccountsError> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| AccountsError::Task(e.to_string()))?
}

impl Accounts {
    /// Opens (creating if needed) the database at `path` and brings its schema up to date.
    pub fn open(path: &Path, config: AccountsConfig) -> Result<Self, AccountsError> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| {
                AccountsError::Invalid(format!("cannot create {}: {e}", parent.display()))
            })?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::from_connection(conn, config)
    }

    /// A private database that disappears with the value. For tests and demos.
    pub fn open_in_memory(config: AccountsConfig) -> Result<Self, AccountsError> {
        Self::from_connection(Connection::open_in_memory()?, config)
    }

    fn from_connection(
        mut conn: Connection,
        config: AccountsConfig,
    ) -> Result<Self, AccountsError> {
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        schema::migrate(&mut conn)?;
        let cost = config.hash_cost;
        let params = Params::new(cost.memory_kib, cost.iterations, cost.parallelism, None)
            .map_err(|e| AccountsError::Hash(e.to_string()))?;
        let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let mut decoy = [0u8; 16];
        getrandom::fill(&mut decoy).map_err(|e| AccountsError::Random(e.to_string()))?;
        let decoy_hash = argon2
            .hash_password(hex(&decoy).as_bytes())
            .map_err(|e| AccountsError::Hash(e.to_string()))?
            .to_string();
        Ok(Self {
            inner: Arc::new(Inner {
                conn: Mutex::new(conn),
                argon2,
                decoy_hash,
                config,
            }),
        })
    }

    pub fn config(&self) -> &AccountsConfig {
        &self.inner.config
    }

    /// Runs `work` with the connection on a blocking thread.
    async fn db<T, F>(&self, work: F) -> Result<T, AccountsError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, AccountsError> + Send + 'static,
    {
        let inner = Arc::clone(&self.inner);
        blocking(move || work(&mut lock(&inner.conn))).await
    }

    async fn hash(&self, password: String) -> Result<String, AccountsError> {
        let inner = Arc::clone(&self.inner);
        blocking(move || {
            inner
                .argon2
                .hash_password(password.as_bytes())
                .map(|h| h.to_string())
                .map_err(|e| AccountsError::Hash(e.to_string()))
        })
        .await
    }

    /// Checks a password against a stored hash (or the decoy, when there is none).
    async fn verify(&self, password: String, hash: Option<String>) -> Result<bool, AccountsError> {
        let inner = Arc::clone(&self.inner);
        blocking(move || {
            let known = hash.is_some();
            let hash = hash.unwrap_or_else(|| inner.decoy_hash.clone());
            let matches = inner
                .argon2
                .verify_password(password.as_bytes(), hash.as_str())
                .is_ok();
            Ok(known && matches)
        })
        .await
    }

    async fn start_session(&self, user_id: i64) -> Result<SessionToken, AccountsError> {
        let token = SessionToken::generate()?;
        let digest = token.digest();
        let ttl = i64::try_from(self.inner.config.session_ttl.as_secs()).unwrap_or(i64::MAX);
        self.db(move |conn| {
            let now = now();
            conn.execute("DELETE FROM sessions WHERE expires_at <= ?1", [now])?;
            conn.execute(
                "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
                params![digest, user_id, now, now.saturating_add(ttl)],
            )?;
            Ok(())
        })
        .await?;
        Ok(token)
    }

    pub async fn register(
        &self,
        username: &str,
        password: &str,
    ) -> Result<(User, SessionToken), AccountsError> {
        let username = validate::username(username)
            .map_err(AccountsError::Invalid)?
            .to_owned();
        let password = validate::password(password, &username).map_err(AccountsError::Invalid)?;
        let hash = self.hash(password.to_owned()).await?;
        let user = self
            .db(move |conn| {
                let created = now();
                let inserted = conn.execute(
                    "INSERT INTO users (username, password_hash, created_at) VALUES (?1, ?2, ?3)",
                    params![username, hash, created],
                );
                match inserted {
                    Err(rusqlite::Error::SqliteFailure(e, _))
                        if e.code == ErrorCode::ConstraintViolation =>
                    {
                        Err(AccountsError::UsernameTaken)
                    }
                    Err(e) => Err(e.into()),
                    Ok(_) => Ok(User {
                        id: conn.last_insert_rowid(),
                        username,
                        created_at: time(created),
                    }),
                }
            })
            .await?;
        let token = self.start_session(user.id).await?;
        Ok((user, token))
    }

    pub async fn login(
        &self,
        username: &str,
        password: &str,
    ) -> Result<(User, SessionToken), AccountsError> {
        let username = username.trim().to_owned();
        let found = self
            .db(move |conn| {
                Ok(conn
                    .query_row(
                        "SELECT id, username, created_at, password_hash FROM users WHERE username = ?1",
                        [username],
                        |r| Ok((User { id: r.get(0)?, username: r.get(1)?, created_at: time(r.get(2)?) }, r.get::<_, String>(3)?)),
                    )
                    .optional()?)
            })
            .await?;
        let (user, hash) = match found {
            Some((user, hash)) => (Some(user), Some(hash)),
            None => (None, None),
        };
        if !self.verify(password.to_owned(), hash).await? {
            return Err(AccountsError::InvalidCredentials);
        }
        let user = user.ok_or(AccountsError::InvalidCredentials)?;
        let token = self.start_session(user.id).await?;
        Ok((user, token))
    }

    /// The account a session token belongs to, if the session is live.
    pub async fn session_user(&self, token: &SessionToken) -> Result<Option<User>, AccountsError> {
        let digest = token.digest();
        self.db(move |conn| {
            Ok(conn
                .query_row(
                    "SELECT u.id, u.username, u.created_at FROM sessions s JOIN users u ON u.id = s.user_id \
                     WHERE s.token_hash = ?1 AND s.expires_at > ?2",
                    params![digest, now()],
                    |r| Ok(User { id: r.get(0)?, username: r.get(1)?, created_at: time(r.get(2)?) }),
                )
                .optional()?)
        })
        .await
    }

    pub async fn logout(&self, token: &SessionToken) -> Result<(), AccountsError> {
        let digest = token.digest();
        self.db(move |conn| {
            conn.execute("DELETE FROM sessions WHERE token_hash = ?1", [digest])?;
            Ok(())
        })
        .await
    }

    async fn password_hash(&self, user_id: i64) -> Result<Option<String>, AccountsError> {
        self.db(move |conn| {
            Ok(conn
                .query_row(
                    "SELECT password_hash FROM users WHERE id = ?1",
                    [user_id],
                    |r| r.get(0),
                )
                .optional()?)
        })
        .await
    }

    /// Changes the password and signs out every other session, keeping `current`.
    pub async fn change_password(
        &self,
        user: &User,
        current_password: &str,
        new_password: &str,
        current: &SessionToken,
    ) -> Result<(), AccountsError> {
        if !self
            .verify(
                current_password.to_owned(),
                self.password_hash(user.id).await?,
            )
            .await?
        {
            return Err(AccountsError::WrongPassword);
        }
        let new_password =
            validate::password(new_password, &user.username).map_err(AccountsError::Invalid)?;
        let hash = self.hash(new_password.to_owned()).await?;
        let (user_id, keep) = (user.id, current.digest());
        self.db(move |conn| {
            let tx = conn.transaction()?;
            tx.execute(
                "UPDATE users SET password_hash = ?1 WHERE id = ?2",
                params![hash, user_id],
            )?;
            tx.execute(
                "DELETE FROM sessions WHERE user_id = ?1 AND token_hash <> ?2",
                params![user_id, keep],
            )?;
            tx.commit()?;
            Ok(())
        })
        .await
    }

    /// Deletes the account with its sessions and charts, after checking the password.
    pub async fn delete_account(&self, user: &User, password: &str) -> Result<(), AccountsError> {
        if !self
            .verify(password.to_owned(), self.password_hash(user.id).await?)
            .await?
        {
            return Err(AccountsError::WrongPassword);
        }
        let user_id = user.id;
        self.db(move |conn| {
            conn.execute("DELETE FROM users WHERE id = ?1", [user_id])?;
            Ok(())
        })
        .await
    }

    /// The account's charts, most recently saved first.
    pub async fn charts(&self, user: &User) -> Result<Vec<SavedChart>, AccountsError> {
        let user_id = user.id;
        self.db(move |conn| {
            let mut statement = conn.prepare_cached(
                "SELECT id, kind, title, query, created_at, updated_at FROM charts \
                 WHERE user_id = ?1 ORDER BY updated_at DESC, id DESC",
            )?;
            let rows = statement.query_map([user_id], chart_row)?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .await
    }

    /// Saves a chart. Saving the same studio settings again renames and refreshes the
    /// existing entry rather than adding a duplicate.
    pub async fn save_chart(
        &self,
        user: &User,
        chart: NewChart,
    ) -> Result<(SavedChart, Saved), AccountsError> {
        let title = validate::title(&chart.title).map_err(AccountsError::Invalid)?;
        let query = validate::query(&chart.query)
            .map_err(AccountsError::Invalid)?
            .to_owned();
        let (user_id, kind) = (user.id, chart.kind);
        self.db(move |conn| {
            let tx = conn.transaction()?;
            let now = now();
            let existing: Option<i64> = tx
                .query_row(
                    "SELECT id FROM charts WHERE user_id = ?1 AND kind = ?2 AND query = ?3",
                    params![user_id, kind.as_str(), query],
                    |r| r.get(0),
                )
                .optional()?;
            let (id, outcome) = if let Some(id) = existing {
                tx.execute(
                    "UPDATE charts SET title = ?1, updated_at = ?2 WHERE id = ?3",
                    params![title, now, id],
                )?;
                (id, Saved::Updated)
            } else {
                let count: i64 = tx.query_row("SELECT count(*) FROM charts WHERE user_id = ?1", [user_id], |r| r.get(0))?;
                if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_CHARTS {
                    return Err(AccountsError::ChartLimit);
                }
                tx.execute(
                    "INSERT INTO charts (user_id, kind, title, query, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                    params![user_id, kind.as_str(), title, query, now],
                )?;
                (tx.last_insert_rowid(), Saved::Created)
            };
            let chart = tx.query_row(
                "SELECT id, kind, title, query, created_at, updated_at FROM charts WHERE id = ?1",
                [id],
                chart_row,
            )?;
            tx.commit()?;
            Ok((chart, outcome))
        })
        .await
    }

    pub async fn rename_chart(
        &self,
        user: &User,
        id: i64,
        title: &str,
    ) -> Result<SavedChart, AccountsError> {
        let title = validate::title(title).map_err(AccountsError::Invalid)?;
        let user_id = user.id;
        self.db(move |conn| {
            let changed = conn.execute(
                "UPDATE charts SET title = ?1, updated_at = ?2 WHERE id = ?3 AND user_id = ?4",
                params![title, now(), id, user_id],
            )?;
            if changed == 0 {
                return Err(AccountsError::ChartNotFound);
            }
            Ok(conn.query_row(
                "SELECT id, kind, title, query, created_at, updated_at FROM charts WHERE id = ?1",
                [id],
                chart_row,
            )?)
        })
        .await
    }

    pub async fn delete_chart(&self, user: &User, id: i64) -> Result<(), AccountsError> {
        let user_id = user.id;
        self.db(move |conn| {
            let deleted = conn.execute(
                "DELETE FROM charts WHERE id = ?1 AND user_id = ?2",
                params![id, user_id],
            )?;
            if deleted == 0 {
                return Err(AccountsError::ChartNotFound);
            }
            Ok(())
        })
        .await
    }
}

/// A poisoned lock only means another request panicked mid-query; SQLite rolled that
/// statement back, so the connection is still sound to use.
fn lock(conn: &Mutex<Connection>) -> MutexGuard<'_, Connection> {
    conn.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn chart_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SavedChart> {
    let kind: String = r.get(1)?;
    Ok(SavedChart {
        id: r.get(0)?,
        kind: ChartKind::parse(&kind).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(
                1,
                rusqlite::types::Type::Text,
                format!("unknown chart kind `{kind}`").into(),
            )
        })?,
        title: r.get(2)?,
        query: r.get(3)?,
        created_at: time(r.get(4)?),
        updated_at: time(r.get(5)?),
    })
}

#[cfg(test)]
mod tests;
