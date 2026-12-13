//! HTTP access with good manners: an honest user agent, a minimum interval between
//! requests to the same host, bounded retries with backoff (honouring `Retry-After`),
//! and an optional on-disk cache so repeated runs do not re-download unchanged pages.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::future::Future;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use reqwest::StatusCode;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::sync::Mutex;
use tokio::time::Instant;
use url::Url;

#[derive(Debug, Error)]
pub enum FetchError {
    #[error("request to {url} failed: {message}")]
    Network { url: Url, message: String },
    #[error("{url} answered HTTP {status}")]
    Status { url: Url, status: u16 },
    #[error(
        "{url} refused automated access (HTTP {status}). The site may block data-centre \
         addresses or require a browser; try again from another network or use another source"
    )]
    Blocked { url: Url, status: u16 },
    #[error("cache error for {url}: {message}")]
    Cache { url: Url, message: String },
}

/// Retrieves the body of a URL as text.
pub trait Fetch: Send + Sync {
    fn fetch_text(&self, url: &Url) -> impl Future<Output = Result<String, FetchError>> + Send;
}

#[derive(Debug, Clone)]
pub struct PoliteClientConfig {
    pub user_agent: String,
    /// Minimum spacing between requests to the same host.
    pub min_interval: Duration,
    /// Per-host overrides of `min_interval`, for sites that ask for gentler crawling.
    pub host_intervals: HashMap<String, Duration>,
    pub max_retries: u32,
    pub base_backoff: Duration,
    /// Upper bound on any single wait, including server-requested `Retry-After`.
    pub max_backoff: Duration,
    pub timeout: Duration,
    pub cache_dir: Option<PathBuf>,
    pub cache_ttl: Duration,
}

impl Default for PoliteClientConfig {
    fn default() -> Self {
        Self {
            user_agent: concat!(
                "iceplot/",
                env!("CARGO_PKG_VERSION"),
                " (hockey chart builder; respectful season-level fetches)"
            )
            .to_owned(),
            min_interval: Duration::from_secs(2),
            // NST's robots.txt asks every crawler for 240 seconds between requests.
            host_intervals: HashMap::from([(
                "www.naturalstattrick.com".to_owned(),
                Duration::from_secs(240),
            )]),
            max_retries: 3,
            base_backoff: Duration::from_secs(2),
            max_backoff: Duration::from_secs(60),
            timeout: Duration::from_secs(60),
            cache_dir: None,
            cache_ttl: Duration::from_secs(6 * 3600),
        }
    }
}

#[derive(Debug)]
pub struct PoliteClient {
    http: reqwest::Client,
    config: PoliteClientConfig,
    /// Next instant at which each host may be contacted.
    next_slot: Mutex<HashMap<String, Instant>>,
}

impl PoliteClient {
    pub fn new(config: PoliteClientConfig) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .user_agent(&config.user_agent)
            .timeout(config.timeout)
            .build()?;
        Ok(Self {
            http,
            config,
            next_slot: Mutex::new(HashMap::new()),
        })
    }

    /// Reserves the next free slot for the URL's host and sleeps until it arrives.
    async fn wait_turn(&self, url: &Url) {
        let host = url.host_str().unwrap_or_default().to_owned();
        let interval = self
            .config
            .host_intervals
            .get(&host)
            .copied()
            .unwrap_or(self.config.min_interval);
        let slot = {
            let mut slots = self.next_slot.lock().await;
            let now = Instant::now();
            let slot = slots
                .get(&host)
                .copied()
                .filter(|s| *s > now)
                .unwrap_or(now);
            slots.insert(host, slot + interval);
            slot
        };
        tokio::time::sleep_until(slot).await;
    }

    fn backoff(&self, attempt: u32, retry_after: Option<Duration>) -> Duration {
        let exponential = self
            .config
            .base_backoff
            .saturating_mul(2u32.saturating_pow(attempt));
        retry_after
            .unwrap_or(exponential)
            .min(self.config.max_backoff)
    }

    fn cache_path(&self, url: &Url) -> Option<PathBuf> {
        let dir = self.config.cache_dir.as_ref()?;
        let digest = Sha256::digest(url.as_str().as_bytes());
        let name = digest
            .iter()
            .fold(String::with_capacity(64), |mut hex, byte| {
                // Writing to a String cannot fail.
                let _ = write!(hex, "{byte:02x}");
                hex
            });
        Some(dir.join(format!("{name}.body")))
    }

    async fn read_cache(&self, url: &Url) -> Option<String> {
        let path = self.cache_path(url)?;
        let meta = tokio::fs::metadata(&path).await.ok()?;
        let age = SystemTime::now()
            .duration_since(meta.modified().ok()?)
            .unwrap_or_default();
        if age > self.config.cache_ttl {
            return None;
        }
        tokio::fs::read_to_string(&path).await.ok()
    }

    async fn write_cache(&self, url: &Url, body: &str) -> Result<(), FetchError> {
        let Some(path) = self.cache_path(url) else {
            return Ok(());
        };
        let err = |e: std::io::Error| FetchError::Cache {
            url: url.clone(),
            message: e.to_string(),
        };
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(err)?;
        }
        // Write then rename so a crash never leaves a truncated cache entry.
        let tmp = path.with_extension("tmp");
        tokio::fs::write(&tmp, body).await.map_err(err)?;
        tokio::fs::rename(&tmp, &path).await.map_err(err)
    }

    async fn fetch_uncached(&self, url: &Url) -> Result<String, FetchError> {
        let mut attempt = 0;
        loop {
            self.wait_turn(url).await;
            tracing::debug!(%url, attempt, "fetching");
            let outcome = self.http.get(url.clone()).send().await;
            let (retryable, retry_after, error) = match outcome {
                Ok(response) if response.status().is_success() => {
                    return response.text().await.map_err(|e| FetchError::Network {
                        url: url.clone(),
                        message: e.to_string(),
                    });
                }
                Ok(response) => {
                    let status = response.status();
                    let retry_after = response
                        .headers()
                        .get(reqwest::header::RETRY_AFTER)
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.trim().parse::<u64>().ok())
                        .map(Duration::from_secs);
                    let code = status.as_u16();
                    let error =
                        if matches!(status, StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED) {
                            FetchError::Blocked {
                                url: url.clone(),
                                status: code,
                            }
                        } else {
                            FetchError::Status {
                                url: url.clone(),
                                status: code,
                            }
                        };
                    let retryable =
                        status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error();
                    (retryable, retry_after, error)
                }
                Err(e) => (
                    true,
                    None,
                    FetchError::Network {
                        url: url.clone(),
                        message: e.to_string(),
                    },
                ),
            };
            if !retryable || attempt >= self.config.max_retries {
                return Err(error);
            }
            let wait = self.backoff(attempt, retry_after);
            tracing::warn!(%url, attempt, ?wait, %error, "retrying");
            tokio::time::sleep(wait).await;
            attempt += 1;
        }
    }
}

impl Fetch for PoliteClient {
    async fn fetch_text(&self, url: &Url) -> Result<String, FetchError> {
        if let Some(body) = self.read_cache(url).await {
            tracing::debug!(%url, "cache hit");
            return Ok(body);
        }
        let body = self.fetch_uncached(url).await?;
        self.write_cache(url, &body).await?;
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn fast_config() -> PoliteClientConfig {
        PoliteClientConfig {
            min_interval: Duration::from_millis(0),
            host_intervals: HashMap::new(),
            base_backoff: Duration::from_millis(5),
            max_backoff: Duration::from_millis(50),
            ..PoliteClientConfig::default()
        }
    }

    fn url(server: &MockServer, p: &str) -> Url {
        Url::parse(&format!("{}{p}", server.uri())).unwrap()
    }

    #[tokio::test]
    async fn returns_body_and_sends_user_agent() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/ok"))
            .and(wiremock::matchers::header_regex("user-agent", "^iceplot/"))
            .respond_with(ResponseTemplate::new(200).set_body_string("hello"))
            .expect(1)
            .mount(&server)
            .await;
        let client = PoliteClient::new(fast_config()).unwrap();
        assert_eq!(
            client.fetch_text(&url(&server, "/ok")).await.unwrap(),
            "hello"
        );
    }

    #[tokio::test]
    async fn retries_server_errors_then_succeeds() {
        let server = MockServer::start().await;
        Mock::given(path("/flaky"))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(2)
            .mount(&server)
            .await;
        Mock::given(path("/flaky"))
            .respond_with(ResponseTemplate::new(200).set_body_string("finally"))
            .mount(&server)
            .await;
        let client = PoliteClient::new(fast_config()).unwrap();
        assert_eq!(
            client.fetch_text(&url(&server, "/flaky")).await.unwrap(),
            "finally"
        );
    }

    #[tokio::test]
    async fn gives_up_after_max_retries() {
        let server = MockServer::start().await;
        Mock::given(path("/down"))
            .respond_with(ResponseTemplate::new(500))
            .expect(3)
            .mount(&server)
            .await;
        let client = PoliteClient::new(PoliteClientConfig {
            max_retries: 2,
            ..fast_config()
        })
        .unwrap();
        let err = client.fetch_text(&url(&server, "/down")).await.unwrap_err();
        assert!(
            matches!(err, FetchError::Status { status: 500, .. }),
            "{err}"
        );
    }

    #[tokio::test]
    async fn does_not_retry_client_errors_and_flags_blocks() {
        let server = MockServer::start().await;
        Mock::given(path("/blocked"))
            .respond_with(ResponseTemplate::new(403))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(path("/missing"))
            .respond_with(ResponseTemplate::new(404))
            .expect(1)
            .mount(&server)
            .await;
        let client = PoliteClient::new(fast_config()).unwrap();
        let blocked = client
            .fetch_text(&url(&server, "/blocked"))
            .await
            .unwrap_err();
        assert!(matches!(blocked, FetchError::Blocked { status: 403, .. }));
        let missing = client
            .fetch_text(&url(&server, "/missing"))
            .await
            .unwrap_err();
        assert!(matches!(missing, FetchError::Status { status: 404, .. }));
    }

    #[tokio::test]
    async fn honours_retry_after_within_the_cap() {
        let server = MockServer::start().await;
        Mock::given(path("/slow"))
            .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "120"))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(path("/slow"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .mount(&server)
            .await;
        let client = PoliteClient::new(fast_config()).unwrap();
        let started = std::time::Instant::now();
        assert_eq!(
            client.fetch_text(&url(&server, "/slow")).await.unwrap(),
            "ok"
        );
        // Retry-After of 120 s is capped at max_backoff (50 ms).
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn spaces_requests_to_the_same_host() {
        let server = MockServer::start().await;
        Mock::given(path("/x"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let client = PoliteClient::new(PoliteClientConfig {
            min_interval: Duration::from_millis(120),
            ..fast_config()
        })
        .unwrap();
        let started = std::time::Instant::now();
        for _ in 0..3 {
            client.fetch_text(&url(&server, "/x")).await.unwrap();
        }
        assert!(
            started.elapsed() >= Duration::from_millis(240),
            "{:?}",
            started.elapsed()
        );
    }

    #[tokio::test]
    async fn caches_successful_bodies_on_disk() {
        let server = MockServer::start().await;
        Mock::given(path("/cached"))
            .respond_with(ResponseTemplate::new(200).set_body_string("body"))
            .expect(1)
            .mount(&server)
            .await;
        let dir = tempfile::tempdir().unwrap();
        let config = PoliteClientConfig {
            cache_dir: Some(dir.path().to_owned()),
            ..fast_config()
        };
        let client = PoliteClient::new(config.clone()).unwrap();
        let target = url(&server, "/cached");
        assert_eq!(client.fetch_text(&target).await.unwrap(), "body");
        assert_eq!(client.fetch_text(&target).await.unwrap(), "body");
        // A fresh client reuses the same cache directory.
        let again = PoliteClient::new(config).unwrap();
        assert_eq!(again.fetch_text(&target).await.unwrap(), "body");
    }

    #[tokio::test]
    async fn expired_cache_entries_are_refetched() {
        let server = MockServer::start().await;
        Mock::given(path("/stale"))
            .respond_with(ResponseTemplate::new(200).set_body_string("new"))
            .expect(2)
            .mount(&server)
            .await;
        let dir = tempfile::tempdir().unwrap();
        let client = PoliteClient::new(PoliteClientConfig {
            cache_dir: Some(dir.path().to_owned()),
            cache_ttl: Duration::ZERO,
            ..fast_config()
        })
        .unwrap();
        let target = url(&server, "/stale");
        client.fetch_text(&target).await.unwrap();
        tokio::time::sleep(Duration::from_millis(10)).await;
        client.fetch_text(&target).await.unwrap();
    }
}
