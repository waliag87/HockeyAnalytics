//! Sign in with Google: the OpenID Connect authorization-code flow with PKCE, with the
//! server as a confidential client (it holds a client secret; the browser never sees a
//! token).
//!
//! [`Google`] builds the authorization URL, exchanges the code that comes back at the
//! token endpoint, and verifies the ID token in the reply against Google's published
//! signing keys. Every endpoint is injectable through [`Endpoints`], so tests (unit,
//! integration and end-to-end) can stand a fake provider in for Google.

use std::collections::HashMap;
use std::fmt;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::sync::RwLock;
use url::Url;

use crate::accounts::{GoogleIdentity, random_hex};

pub const GOOGLE_AUTHORIZATION_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub const GOOGLE_JWKS_URL: &str = "https://www.googleapis.com/oauth2/v3/certs";
/// Google's ID tokens give their issuer in either of these forms.
pub const GOOGLE_ISSUERS: [&str; 2] = ["https://accounts.google.com", "accounts.google.com"];
/// Where Google sends people back to, below the site's public URL.
pub const CALLBACK_PATH: &str = "/api/v1/auth/google/callback";

/// How long fetched signing keys are trusted before they are fetched again.
const KEY_MAX_AGE: Duration = Duration::from_secs(60 * 60);
/// Clock skew tolerated on `exp` and `iat`.
const LEEWAY_SECONDS: u64 = 60;
const HTTP_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Error)]
pub enum GoogleError {
    /// Google could not be reached, or answered with a server error.
    #[error("Google could not be reached: {0}")]
    Unreachable(String),
    /// Google refused the code exchange, for example because the code was already used.
    #[error("Google refused the code exchange: {0}")]
    Refused(String),
    /// The ID token failed verification.
    #[error("the ID token is not valid: {0}")]
    InvalidToken(String),
    #[error("Google has not verified the account's email address")]
    UnverifiedEmail,
    #[error("{0}")]
    Config(String),
    #[error("randomness unavailable: {0}")]
    Random(String),
}

fn invalid(error: impl fmt::Display) -> GoogleError {
    GoogleError::InvalidToken(error.to_string())
}

fn unreachable(error: impl fmt::Display) -> GoogleError {
    GoogleError::Unreachable(error.to_string())
}

/// Where the identity provider lives: Google's own endpoints in production, a fake
/// provider in tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub authorization: Url,
    pub token: Url,
    pub jwks: Url,
    /// Accepted values of the ID token's `iss` claim.
    pub issuers: Vec<String>,
}

impl Endpoints {
    pub fn google() -> Result<Self, GoogleError> {
        let parse = |raw: &str| Url::parse(raw).map_err(|e| GoogleError::Config(e.to_string()));
        Ok(Self {
            authorization: parse(GOOGLE_AUTHORIZATION_URL)?,
            token: parse(GOOGLE_TOKEN_URL)?,
            jwks: parse(GOOGLE_JWKS_URL)?,
            issuers: GOOGLE_ISSUERS.map(str::to_owned).to_vec(),
        })
    }
}

/// The OAuth client registered in Google Cloud Console. `Debug` hides the secret.
#[derive(Clone)]
pub struct GoogleConfig {
    pub client_id: String,
    pub client_secret: String,
    /// `{public URL}/api/v1/auth/google/callback`, exactly as registered with Google.
    pub redirect_uri: Url,
    pub endpoints: Endpoints,
}

impl fmt::Debug for GoogleConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GoogleConfig")
            .field("client_id", &self.client_id)
            .field("redirect_uri", &self.redirect_uri.as_str())
            .field("endpoints", &self.endpoints)
            .finish_non_exhaustive()
    }
}

impl GoogleConfig {
    /// `public_url` is where people reach the site, such as `https://iceplot.example`.
    pub fn new(
        client_id: &str,
        client_secret: &str,
        public_url: &str,
        endpoints: Endpoints,
    ) -> Result<Self, GoogleError> {
        let (client_id, client_secret) = (client_id.trim(), client_secret.trim());
        if client_id.is_empty() || client_secret.is_empty() {
            return Err(GoogleError::Config(
                "the Google client id and client secret must not be empty".into(),
            ));
        }
        let public = Url::parse(public_url.trim())
            .map_err(|e| GoogleError::Config(format!("the public URL `{public_url}`: {e}")))?;
        if !matches!(public.scheme(), "http" | "https")
            || public.query().is_some()
            || public.fragment().is_some()
        {
            return Err(GoogleError::Config(format!(
                "the public URL `{public_url}` must be an http(s) URL without a query or fragment"
            )));
        }
        let base = public.as_str().trim_end_matches('/');
        let redirect_uri = Url::parse(&format!("{base}{CALLBACK_PATH}"))
            .map_err(|e| GoogleError::Config(e.to_string()))?;
        Ok(Self {
            client_id: client_id.to_owned(),
            client_secret: client_secret.to_owned(),
            redirect_uri,
            endpoints,
        })
    }
}

/// The three secrets of one sign-in attempt: `state` (bound to the browser by a
/// cookie), the ID-token `nonce`, and the PKCE `code_verifier`. `Debug` hides them.
#[derive(Clone, PartialEq, Eq)]
pub struct Challenge {
    pub state: String,
    pub nonce: String,
    pub code_verifier: String,
}

impl fmt::Debug for Challenge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Challenge(…)")
    }
}

impl Challenge {
    /// Bytes of randomness in each secret. As hex, the verifier is 64 characters,
    /// inside PKCE's 43 to 128.
    const BYTES: usize = 32;

    pub fn generate() -> Result<Self, GoogleError> {
        let random = || random_hex(Self::BYTES).map_err(|e| GoogleError::Random(e.to_string()));
        Ok(Self {
            state: random()?,
            nonce: random()?,
            code_verifier: random()?,
        })
    }

    /// Whether `raw` has the shape of a generated `state`, so junk never reaches the
    /// database.
    pub fn is_well_formed_state(raw: &str) -> bool {
        raw.len() == Self::BYTES * 2 && raw.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }

    /// The PKCE `S256` challenge sent to Google with the authorization request.
    pub fn code_challenge(&self) -> String {
        pkce_challenge(&self.code_verifier)
    }
}

/// `BASE64URL(SHA256(verifier))`, unpadded (RFC 7636, section 4.2).
pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

#[derive(Default)]
struct KeyCache {
    keys: HashMap<String, DecodingKey>,
    fetched_at: Option<Instant>,
}

impl KeyCache {
    fn fresh(&self, kid: &str) -> Option<DecodingKey> {
        self.fetched_at
            .filter(|at| at.elapsed() < KEY_MAX_AGE)
            .and_then(|_| self.keys.get(kid).cloned())
    }
}

/// Talks to Google (or a stand-in) for one sign-in.
pub struct Google {
    config: GoogleConfig,
    http: reqwest::Client,
    keys: RwLock<KeyCache>,
}

impl fmt::Debug for Google {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Google")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    id_token: String,
}

#[derive(Deserialize)]
struct TokenError {
    error: String,
}

#[derive(Deserialize)]
struct Jwks {
    keys: Vec<Jwk>,
}

#[derive(Deserialize)]
struct Jwk {
    kty: String,
    kid: Option<String>,
    n: Option<String>,
    e: Option<String>,
    alg: Option<String>,
    #[serde(rename = "use")]
    usage: Option<String>,
}

/// Google sends `email_verified` as a boolean; very old tokens used a string.
#[derive(Deserialize)]
#[serde(untagged)]
enum Flag {
    Bool(bool),
    Text(String),
}

impl Flag {
    fn is_true(&self) -> bool {
        match self {
            Self::Bool(value) => *value,
            Self::Text(text) => text == "true",
        }
    }
}

/// The ID-token claims read after the signature, `iss`, `aud`, `exp` and `iat` have
/// been checked by [`jsonwebtoken`].
#[derive(Deserialize)]
struct Claims {
    sub: String,
    nonce: Option<String>,
    azp: Option<String>,
    email: Option<String>,
    email_verified: Option<Flag>,
    name: Option<String>,
}

impl Google {
    pub fn new(config: GoogleConfig) -> Result<Self, GoogleError> {
        let http = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            // The token endpoint is called with a secret; never follow it elsewhere.
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("iceplot/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| GoogleError::Config(e.to_string()))?;
        Ok(Self {
            config,
            http,
            keys: RwLock::new(KeyCache::default()),
        })
    }

    pub fn config(&self) -> &GoogleConfig {
        &self.config
    }

    /// Where to send the browser to sign in.
    pub fn authorization_url(&self, challenge: &Challenge) -> Url {
        let mut url = self.config.endpoints.authorization.clone();
        url.query_pairs_mut()
            .append_pair("client_id", &self.config.client_id)
            .append_pair("redirect_uri", self.config.redirect_uri.as_str())
            .append_pair("response_type", "code")
            .append_pair("scope", "openid email profile")
            .append_pair("state", &challenge.state)
            .append_pair("nonce", &challenge.nonce)
            .append_pair("code_challenge", &challenge.code_challenge())
            .append_pair("code_challenge_method", "S256")
            .append_pair("prompt", "select_account");
        url
    }

    /// Exchanges an authorization code for tokens and returns the verified identity in
    /// the ID token, which must carry `nonce`.
    pub async fn exchange(
        &self,
        code: &str,
        code_verifier: &str,
        nonce: &str,
    ) -> Result<GoogleIdentity, GoogleError> {
        let response = self
            .http
            .post(self.config.endpoints.token.clone())
            .header(reqwest::header::ACCEPT, "application/json")
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", self.config.redirect_uri.as_str()),
                ("client_id", &self.config.client_id),
                ("client_secret", &self.config.client_secret),
                ("code_verifier", code_verifier),
            ])
            .send()
            .await
            .map_err(unreachable)?;
        let status = response.status();
        let body = response.bytes().await.map_err(unreachable)?;
        if status.is_server_error() {
            return Err(GoogleError::Unreachable(format!(
                "the token endpoint answered {status}"
            )));
        }
        if !status.is_success() {
            let reason = serde_json::from_slice::<TokenError>(&body)
                .map_or_else(|_| status.to_string(), |e| e.error);
            return Err(GoogleError::Refused(reason));
        }
        let tokens: TokenResponse = serde_json::from_slice(&body)
            .map_err(|e| GoogleError::Refused(format!("unreadable token response: {e}")))?;
        self.verify_id_token(&tokens.id_token, nonce).await
    }

    /// Checks an ID token as OpenID Connect Core 3.1.3.7 asks: an RS256 signature by
    /// one of the provider's published keys, an accepted issuer, this client as the
    /// audience (and authorized party, when named), not expired, issued for this
    /// attempt (`nonce`), and a verified email address.
    pub async fn verify_id_token(
        &self,
        id_token: &str,
        nonce: &str,
    ) -> Result<GoogleIdentity, GoogleError> {
        let header = jsonwebtoken::decode_header(id_token).map_err(invalid)?;
        if header.alg != Algorithm::RS256 {
            return Err(invalid(format_args!(
                "unexpected algorithm {:?}",
                header.alg
            )));
        }
        let kid = header.kid.ok_or_else(|| invalid("no key id"))?;
        let key = self.key(&kid).await?;

        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&[&self.config.client_id]);
        validation.set_issuer(&self.config.endpoints.issuers);
        validation.set_required_spec_claims(&["exp", "iat", "iss", "aud", "sub"]);
        validation.leeway = LEEWAY_SECONDS;
        let claims = jsonwebtoken::decode::<Claims>(id_token, &key, &validation)
            .map_err(invalid)?
            .claims;

        if claims.nonce.as_deref() != Some(nonce) {
            return Err(invalid("the nonce does not match this sign-in attempt"));
        }
        if claims
            .azp
            .as_deref()
            .is_some_and(|azp| azp != self.config.client_id)
        {
            return Err(invalid("issued to another client"));
        }
        let email = claims
            .email
            .filter(|email| !email.trim().is_empty())
            .ok_or_else(|| invalid("no email address"))?;
        if !claims.email_verified.as_ref().is_some_and(Flag::is_true) {
            return Err(GoogleError::UnverifiedEmail);
        }
        Ok(GoogleIdentity {
            subject: claims.sub,
            email,
            name: claims.name.unwrap_or_default(),
        })
    }

    /// The signing key named `kid`. Keys are cached for an hour; a `kid` not in the
    /// cache (Google rotates its keys every few weeks) fetches them again at once.
    ///
    /// Refetching on any unknown `kid` is safe from abuse: ID tokens only ever arrive
    /// from the token endpoint over TLS, and each one needs a fresh, rate-limited
    /// sign-in attempt, so an outsider cannot make the server fetch keys at will.
    async fn key(&self, kid: &str) -> Result<DecodingKey, GoogleError> {
        if let Some(key) = self.keys.read().await.fresh(kid) {
            return Ok(key);
        }
        // Holding the write lock while fetching lets concurrent sign-ins share a fetch.
        let mut cache = self.keys.write().await;
        if let Some(key) = cache.fresh(kid) {
            return Ok(key);
        }
        *cache = KeyCache {
            keys: self.fetch_keys().await?,
            fetched_at: Some(Instant::now()),
        };
        cache
            .keys
            .get(kid)
            .cloned()
            .ok_or_else(|| invalid(format_args!("signed with an unknown key `{kid}`")))
    }

    async fn fetch_keys(&self) -> Result<HashMap<String, DecodingKey>, GoogleError> {
        let response = self
            .http
            .get(self.config.endpoints.jwks.clone())
            .send()
            .await
            .map_err(unreachable)?;
        let status = response.status();
        if !status.is_success() {
            return Err(GoogleError::Unreachable(format!(
                "the key endpoint answered {status}"
            )));
        }
        let body = response.bytes().await.map_err(unreachable)?;
        let jwks: Jwks = serde_json::from_slice(&body)
            .map_err(|e| GoogleError::Unreachable(format!("unreadable signing keys: {e}")))?;
        Ok(jwks
            .keys
            .into_iter()
            .filter(|k| k.kty == "RSA")
            .filter(|k| k.usage.as_deref().is_none_or(|u| u == "sig"))
            .filter(|k| k.alg.as_deref().is_none_or(|a| a == "RS256"))
            .filter_map(|k| {
                let key = DecodingKey::from_rsa_components(k.n.as_deref()?, k.e.as_deref()?);
                Some((k.kid?, key.ok()?))
            })
            .collect())
    }
}

/// A `return_to` path is followed only when it stays on this site: it must start with
/// exactly one `/` (not `//` or `/\`, which browsers read as another host), and hold
/// only printable ASCII without backslashes. Anything else falls back to `/`.
pub fn safe_return_to(raw: Option<&str>) -> String {
    const MAX: usize = 2_048;
    raw.filter(|path| {
        path.len() <= MAX
            && path.starts_with('/')
            && !path.starts_with("//")
            && path.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')
    })
    .unwrap_or("/")
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> GoogleConfig {
        GoogleConfig::new(
            "client-123.apps.googleusercontent.com",
            "secret",
            "https://iceplot.example/",
            Endpoints::google().unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn computes_the_rfc_7636_example_challenge() {
        // RFC 7636, appendix B.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn challenges_are_random_well_formed_and_redacted() {
        let a = Challenge::generate().unwrap();
        let b = Challenge::generate().unwrap();
        assert_ne!(a, b);
        assert_ne!(a.state, a.nonce);
        assert!(Challenge::is_well_formed_state(&a.state));
        assert!((43..=128).contains(&a.code_verifier.len()));
        assert_eq!(format!("{a:?}"), "Challenge(…)");
        for junk in ["", "abc", &"G".repeat(64), &"a".repeat(65)] {
            assert!(!Challenge::is_well_formed_state(junk), "{junk}");
        }
    }

    #[test]
    fn builds_the_authorization_url() {
        let google = Google::new(config()).unwrap();
        let challenge = Challenge::generate().unwrap();
        let url = google.authorization_url(&challenge);
        assert_eq!(
            url.as_str().split('?').next(),
            Some(GOOGLE_AUTHORIZATION_URL)
        );
        let query: HashMap<_, _> = url.query_pairs().into_owned().collect();
        let expect = [
            ("client_id", "client-123.apps.googleusercontent.com"),
            (
                "redirect_uri",
                "https://iceplot.example/api/v1/auth/google/callback",
            ),
            ("response_type", "code"),
            ("scope", "openid email profile"),
            ("code_challenge_method", "S256"),
            ("prompt", "select_account"),
            ("state", challenge.state.as_str()),
            ("nonce", challenge.nonce.as_str()),
        ];
        for (name, value) in expect {
            assert_eq!(query.get(name).map(String::as_str), Some(value), "{name}");
        }
        assert_eq!(query["code_challenge"], challenge.code_challenge());
        assert!(!url.as_str().contains(&challenge.code_verifier));
        assert!(!url.as_str().contains("secret"));
    }

    #[test]
    fn validates_the_configuration() {
        let endpoints = Endpoints::google().unwrap();
        let with_path = GoogleConfig::new(
            "id",
            "secret",
            "https://example.org/iceplot",
            endpoints.clone(),
        )
        .unwrap();
        assert_eq!(
            with_path.redirect_uri.as_str(),
            "https://example.org/iceplot/api/v1/auth/google/callback"
        );
        for (id, secret, url) in [
            ("", "secret", "https://example.org"),
            ("id", " ", "https://example.org"),
            ("id", "secret", "example.org"),
            ("id", "secret", "ftp://example.org"),
            ("id", "secret", "https://example.org/?a=b"),
        ] {
            assert!(
                GoogleConfig::new(id, secret, url, endpoints.clone()).is_err(),
                "{id} {secret} {url}"
            );
        }
        let shown = format!("{:?}", config());
        assert!(!shown.contains("secret"), "{shown}");
    }

    #[test]
    fn return_to_stays_on_this_site() {
        for ok in [
            "/",
            "/make?chart=bar&metric=goals_per60",
            "/my-charts",
            "/a/b%2F%2Fc",
        ] {
            assert_eq!(safe_return_to(Some(ok)), ok);
        }
        for bad in [
            None,
            Some(""),
            Some("make"),
            Some("//evil.example"),
            Some("/\\evil.example"),
            Some("/ok\\..\\evil"),
            Some("https://evil.example/"),
            Some("javascript:alert(1)"),
            Some(" /leading-space"),
            Some("/with space"),
            Some("/line\r\nSet-Cookie: x=y"),
            Some("/caf\u{e9}"),
        ] {
            assert_eq!(safe_return_to(bad), "/", "{bad:?}");
        }
        assert_eq!(
            safe_return_to(Some(&format!("/{}", "a".repeat(3_000)))),
            "/"
        );
    }
}
