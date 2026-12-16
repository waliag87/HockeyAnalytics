//! User accounts, sign-in sessions and saved charts, kept in PostgreSQL (the tables
//! are created by `iceplot_db`'s migrations).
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
pub mod validate;

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use iceplot_db::tokio_postgres::Row;
use iceplot_db::{Db, DbError};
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
    Database(#[from] DbError),
    #[error("randomness unavailable: {0}")]
    Random(String),
}

impl From<iceplot_db::tokio_postgres::Error> for AccountsError {
    fn from(error: iceplot_db::tokio_postgres::Error) -> Self {
        Self::Database(error.into())
    }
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
    db: Db,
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

/// Seconds, as PostgreSQL multiplies them into an interval.
fn seconds(duration: Duration) -> f64 {
    duration.as_secs_f64()
}

const USER_COLUMNS: &str = "u.id, u.name, u.email, u.created_at";
const CHART_COLUMNS: &str = "id, kind, title, query, created_at, updated_at";

fn user_row(r: &Row) -> User {
    User {
        id: r.get(0),
        name: r.get(1),
        email: r.get(2),
        created_at: r.get(3),
    }
}

impl Accounts {
    /// Accounts in `db`, whose schema must be migrated (`Db::migrate`).
    pub fn new(db: Db, config: AccountsConfig) -> Self {
        Self {
            inner: Arc::new(Inner { db, config }),
        }
    }

    pub fn config(&self) -> &AccountsConfig {
        &self.inner.config
    }

    async fn client(&self) -> Result<iceplot_db::Client, AccountsError> {
        Ok(self.inner.db.client().await?)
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
        let client = self.client().await?;
        client
            .execute(
                "DELETE FROM sign_in_attempts WHERE expires_at <= now()",
                &[],
            )
            .await?;
        client
            .execute(
                "INSERT INTO sign_in_attempts (state_hash, nonce, code_verifier, return_to, expires_at)
                 VALUES ($1::bytea, $2::text, $3::text, $4::text,
                         now() + $5::float8 * interval '1 second')",
                &[
                    &state_hash,
                    &attempt.nonce,
                    &attempt.code_verifier,
                    &attempt.return_to,
                    &ttl,
                ],
            )
            .await?;
        Ok(())
    }

    /// Removes and returns the attempt saved under `state`, if it exists and has not
    /// expired. A second call with the same `state` finds nothing, so a callback URL
    /// cannot be replayed.
    pub async fn take_sign_in_attempt(
        &self,
        state: &str,
    ) -> Result<Option<SignInAttempt>, AccountsError> {
        let state_hash = sha256(state);
        let found = self
            .client()
            .await?
            .query_opt(
                "DELETE FROM sign_in_attempts WHERE state_hash = $1::bytea
                 RETURNING nonce, code_verifier, return_to, expires_at > now()",
                &[&state_hash],
            )
            .await?;
        Ok(found
            .filter(|r| r.get::<_, bool>(3))
            .map(|r| SignInAttempt {
                nonce: r.get(0),
                code_verifier: r.get(1),
                return_to: r.get(2),
            }))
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

        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        // `xmax = 0` holds for a row this statement inserted, not for one it updated.
        let row = tx
            .query_one(
                &format!(
                    "INSERT INTO users AS u (google_sub, email, name) VALUES ($1::text, $2::text, $3::text)
                     ON CONFLICT (google_sub) DO UPDATE SET email = EXCLUDED.email, name = EXCLUDED.name
                     RETURNING {USER_COLUMNS}, (u.xmax = 0) AS inserted"
                ),
                &[&subject, &email, &name],
            )
            .await?;
        let user = user_row(&row);
        let arrival = if row.get::<_, bool>(4) {
            Arrival::New
        } else {
            Arrival::Returning
        };
        tx.execute("DELETE FROM sessions WHERE expires_at <= now()", &[])
            .await?;
        tx.execute(
            "INSERT INTO sessions (token_hash, user_id, expires_at)
             VALUES ($1::bytea, $2::int8, now() + $3::float8 * interval '1 second')",
            &[&digest, &user.id, &ttl],
        )
        .await?;
        tx.commit().await?;
        Ok((user, arrival, token))
    }

    /// The account a session token belongs to, if the session is live.
    pub async fn session_user(&self, token: &SessionToken) -> Result<Option<User>, AccountsError> {
        let digest = token.digest();
        let row = self
            .client()
            .await?
            .query_opt(
                &format!(
                    "SELECT {USER_COLUMNS} FROM sessions s JOIN users u ON u.id = s.user_id
                     WHERE s.token_hash = $1::bytea AND s.expires_at > now()"
                ),
                &[&digest],
            )
            .await?;
        Ok(row.as_ref().map(user_row))
    }

    pub async fn logout(&self, token: &SessionToken) -> Result<(), AccountsError> {
        let digest = token.digest();
        self.client()
            .await?
            .execute(
                "DELETE FROM sessions WHERE token_hash = $1::bytea",
                &[&digest],
            )
            .await?;
        Ok(())
    }

    /// Deletes the account with all its sessions and saved charts.
    pub async fn delete_account(&self, user: &User) -> Result<(), AccountsError> {
        self.client()
            .await?
            .execute("DELETE FROM users WHERE id = $1::int8", &[&user.id])
            .await?;
        Ok(())
    }

    /// The account's charts, most recently saved first.
    pub async fn charts(&self, user: &User) -> Result<Vec<SavedChart>, AccountsError> {
        self.client()
            .await?
            .query(
                &format!(
                    "SELECT {CHART_COLUMNS} FROM charts WHERE user_id = $1::int8
                     ORDER BY updated_at DESC, id DESC"
                ),
                &[&user.id],
            )
            .await?
            .iter()
            .map(chart_row)
            .collect()
    }

    /// Saves a chart. Saving the same studio settings again renames and refreshes the
    /// existing entry rather than adding a duplicate.
    pub async fn save_chart(
        &self,
        user: &User,
        chart: NewChart,
    ) -> Result<(SavedChart, Saved), AccountsError> {
        let title = validate::title(&chart.title).map_err(AccountsError::Invalid)?;
        let query = validate::query(&chart.query).map_err(AccountsError::Invalid)?;
        let kind = chart.kind.as_str();

        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        // Serializes one account's saves, so two at once cannot both pass the cap.
        tx.execute(
            "SELECT 1 FROM users WHERE id = $1::int8 FOR UPDATE",
            &[&user.id],
        )
        .await?;
        let updated = tx
            .query_opt(
                &format!(
                    "UPDATE charts SET title = $4::text, updated_at = now()
                     WHERE user_id = $1::int8 AND kind = $2::text AND query = $3::text
                     RETURNING {CHART_COLUMNS}"
                ),
                &[&user.id, &kind, &query, &title],
            )
            .await?;
        let (row, outcome) = if let Some(row) = updated {
            (row, Saved::Updated)
        } else {
            let count: i64 = tx
                .query_one(
                    "SELECT count(*) FROM charts WHERE user_id = $1::int8",
                    &[&user.id],
                )
                .await?
                .get(0);
            if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_CHARTS {
                return Err(AccountsError::ChartLimit);
            }
            let row = tx
                .query_one(
                    &format!(
                        "INSERT INTO charts (user_id, kind, title, query)
                         VALUES ($1::int8, $2::text, $4::text, $3::text)
                         RETURNING {CHART_COLUMNS}"
                    ),
                    &[&user.id, &kind, &query, &title],
                )
                .await?;
            (row, Saved::Created)
        };
        let chart = chart_row(&row)?;
        tx.commit().await?;
        Ok((chart, outcome))
    }

    pub async fn rename_chart(
        &self,
        user: &User,
        id: i64,
        title: &str,
    ) -> Result<SavedChart, AccountsError> {
        let title = validate::title(title).map_err(AccountsError::Invalid)?;
        let row = self
            .client()
            .await?
            .query_opt(
                &format!(
                    "UPDATE charts SET title = $1::text, updated_at = now()
                     WHERE id = $2::int8 AND user_id = $3::int8
                     RETURNING {CHART_COLUMNS}"
                ),
                &[&title, &id, &user.id],
            )
            .await?
            .ok_or(AccountsError::ChartNotFound)?;
        chart_row(&row)
    }

    pub async fn delete_chart(&self, user: &User, id: i64) -> Result<(), AccountsError> {
        let deleted = self
            .client()
            .await?
            .execute(
                "DELETE FROM charts WHERE id = $1::int8 AND user_id = $2::int8",
                &[&id, &user.id],
            )
            .await?;
        if deleted == 0 {
            return Err(AccountsError::ChartNotFound);
        }
        Ok(())
    }
}

fn chart_row(r: &Row) -> Result<SavedChart, AccountsError> {
    let kind: &str = r.get(1);
    Ok(SavedChart {
        id: r.get(0),
        kind: ChartKind::parse(kind).ok_or_else(|| {
            AccountsError::Database(DbError::Corrupt(format!("unknown chart kind `{kind}`")))
        })?,
        title: r.get(2),
        query: r.get(3),
        created_at: r.get(4),
        updated_at: r.get(5),
    })
}

#[cfg(test)]
mod tests;
