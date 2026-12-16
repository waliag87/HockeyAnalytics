//! User accounts, sign-in sessions and saved charts, kept in SQLite.
//!
//! * Accounts come from Google: one per Google subject id (`sub`), holding only that
//!   id, the email address, the display name and when the account was created. There
//!   are no passwords. Signing in again refreshes the email address and name.
//! * A sign-in attempt (the `state`, nonce and PKCE verifier of one visit to Google) is
//!   kept server-side for ten minutes and can be used once. See [`SignInAttempt`].
//! * A session is a random 256-bit token held by the browser in an `HttpOnly` cookie;
//!   the database keeps only its SHA-256, so a leaked database cannot sign anyone in.
//! * Every saved-chart query is scoped to its owner: another account's chart behaves
//!   exactly like one that does not exist.

mod limiter;
mod schema;
pub mod validate;

use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, params};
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
    #[error("That chart was not found in your saved charts.")]
    ChartNotFound,
    #[error(
        "You have {MAX_CHARTS} saved charts, the most an account can keep. Delete some to save more."
    )]
    ChartLimit,
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("randomness unavailable: {0}")]
    Random(String),
    #[error("background task failed: {0}")]
    Task(String),
}

#[derive(Debug, Clone)]
pub struct AccountsConfig {
    pub session_ttl: Duration,
    /// How long someone has to finish signing in at Google.
    pub sign_in_ttl: Duration,
}

impl Default for AccountsConfig {
    fn default() -> Self {
        Self {
            session_ttl: Duration::from_secs(30 * 24 * 3600),
            sign_in_ttl: Duration::from_secs(10 * 60),
        }
    }
}

/// A signed-in account, as the API shows it. The Google subject id stays private.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub created_at: DateTime<Utc>,
}

/// Who Google says signed in, after the ID token has been verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoogleIdentity {
    /// Google's stable, never-reassigned account id: the only thing accounts are
    /// matched on.
    pub subject: String,
    /// Verified by Google, but it can change, so it is profile data, not identity.
    pub email: String,
    pub name: String,
}

/// Whether signing in created the account or found it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    New,
    Returning,
}

/// What the server keeps about one visit to Google, keyed by its `state`.
#[derive(Clone, PartialEq, Eq)]
pub struct SignInAttempt {
    /// Must come back inside the ID token, tying the token to this attempt.
    pub nonce: String,
    /// The PKCE secret whose hash went to Google with the authorization request.
    pub code_verifier: String,
    /// A path on this site to return to afterwards.
    pub return_to: String,
}

impl fmt::Debug for SignInAttempt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignInAttempt")
            .field("return_to", &self.return_to)
            .finish_non_exhaustive()
    }
}

/// `bytes` random bytes from the operating system, as lowercase hex.
pub fn random_hex(bytes: usize) -> Result<String, AccountsError> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer).map_err(|e| AccountsError::Random(e.to_string()))?;
    Ok(hex(&buffer))
}

fn sha256(text: &str) -> Vec<u8> {
    Sha256::digest(text.as_bytes()).to_vec()
}

/// The secret a browser holds to stay signed in. Its `Debug` output is redacted.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionToken(String);

impl SessionToken {
    const BYTES: usize = 32;

    fn generate() -> Result<Self, AccountsError> {
        random_hex(Self::BYTES).map(Self)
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
        sha256(&self.0)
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

fn seconds(duration: Duration) -> i64 {
    i64::try_from(duration.as_secs()).unwrap_or(i64::MAX)
}

fn user_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<User> {
    Ok(User {
        id: r.get(0)?,
        name: r.get(1)?,
        email: r.get(2)?,
        created_at: time(r.get(3)?),
    })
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
        Ok(Self {
            inner: Arc::new(Inner {
                conn: Mutex::new(conn),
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
        tokio::task::spawn_blocking(move || work(&mut lock(&inner.conn)))
            .await
            .map_err(|e| AccountsError::Task(e.to_string()))?
    }

    /// Remembers a sign-in attempt under its `state` until it is taken or expires.
    /// Expired attempts are swept out at the same time.
    pub async fn save_sign_in_attempt(
        &self,
        state: &str,
        attempt: SignInAttempt,
    ) -> Result<(), AccountsError> {
        let state_hash = sha256(state);
        let ttl = seconds(self.inner.config.sign_in_ttl);
        self.db(move |conn| {
            let now = now();
            conn.execute("DELETE FROM sign_in_attempts WHERE expires_at <= ?1", [now])?;
            conn.execute(
                "INSERT INTO sign_in_attempts (state_hash, nonce, code_verifier, return_to, expires_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    state_hash,
                    attempt.nonce,
                    attempt.code_verifier,
                    attempt.return_to,
                    now.saturating_add(ttl)
                ],
            )?;
            Ok(())
        })
        .await
    }

    /// Removes and returns the attempt saved under `state`, if it exists and has not
    /// expired. A second call with the same `state` finds nothing, so a callback URL
    /// cannot be replayed.
    pub async fn take_sign_in_attempt(
        &self,
        state: &str,
    ) -> Result<Option<SignInAttempt>, AccountsError> {
        let state_hash = sha256(state);
        self.db(move |conn| {
            let found = conn
                .query_row(
                    "DELETE FROM sign_in_attempts WHERE state_hash = ?1 \
                     RETURNING nonce, code_verifier, return_to, expires_at",
                    [state_hash],
                    |r| {
                        Ok((
                            SignInAttempt {
                                nonce: r.get(0)?,
                                code_verifier: r.get(1)?,
                                return_to: r.get(2)?,
                            },
                            r.get::<_, i64>(3)?,
                        ))
                    },
                )
                .optional()?;
            Ok(found.and_then(|(attempt, expires_at)| (expires_at > now()).then_some(attempt)))
        })
        .await
    }

    /// Finds or creates the account for a verified Google identity, refreshes its email
    /// address and name, and starts a new session for it.
    pub async fn sign_in_with_google(
        &self,
        identity: GoogleIdentity,
    ) -> Result<(User, Arrival, SessionToken), AccountsError> {
        let subject = identity.subject.trim().to_owned();
        let email = identity.email.trim().to_owned();
        let name = Some(validate::display_name(&identity.name))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| email.clone());
        if subject.is_empty()
            || subject.len() > validate::SUBJECT_MAX
            || !subject.bytes().all(|b| b.is_ascii_graphic())
            || email.is_empty()
            || email.len() > validate::EMAIL_MAX
        {
            return Err(AccountsError::Invalid(
                "Google sent an account id or email address that cannot be used.".into(),
            ));
        }
        let token = SessionToken::generate()?;
        let digest = token.digest();
        let ttl = seconds(self.inner.config.session_ttl);
        let (user, arrival) = self
            .db(move |conn| {
                let tx = conn.transaction()?;
                let now = now();
                let existing: Option<i64> = tx
                    .query_row(
                        "SELECT id FROM users WHERE google_sub = ?1",
                        [&subject],
                        |r| r.get(0),
                    )
                    .optional()?;
                let arrival = if let Some(id) = existing {
                    tx.execute(
                        "UPDATE users SET email = ?1, name = ?2 WHERE id = ?3",
                        params![email, name, id],
                    )?;
                    Arrival::Returning
                } else {
                    tx.execute(
                        "INSERT INTO users (google_sub, email, name, created_at) VALUES (?1, ?2, ?3, ?4)",
                        params![subject, email, name, now],
                    )?;
                    Arrival::New
                };
                let user = tx.query_row(
                    "SELECT id, name, email, created_at FROM users WHERE google_sub = ?1",
                    [&subject],
                    user_row,
                )?;
                tx.execute("DELETE FROM sessions WHERE expires_at <= ?1", [now])?;
                tx.execute(
                    "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES (?1, ?2, ?3, ?4)",
                    params![digest, user.id, now, now.saturating_add(ttl)],
                )?;
                tx.commit()?;
                Ok((user, arrival))
            })
            .await?;
        Ok((user, arrival, token))
    }

    /// The account a session token belongs to, if the session is live.
    pub async fn session_user(&self, token: &SessionToken) -> Result<Option<User>, AccountsError> {
        let digest = token.digest();
        self.db(move |conn| {
            Ok(conn
                .query_row(
                    "SELECT u.id, u.name, u.email, u.created_at FROM sessions s JOIN users u ON u.id = s.user_id \
                     WHERE s.token_hash = ?1 AND s.expires_at > ?2",
                    params![digest, now()],
                    user_row,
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

    /// Deletes the account with all its sessions and saved charts.
    pub async fn delete_account(&self, user: &User) -> Result<(), AccountsError> {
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
