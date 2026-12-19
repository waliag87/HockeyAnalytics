//! HTTP access with good manners: an honest user agent, each site's robots.txt
//! (its disallowed paths and the crawl delay it asks for), a minimum interval between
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

use crate::robots::Robots;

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
    #[error("{url} is disallowed for crawlers by the site's robots.txt")]
    Disallowed { url: Url },
}

/// Retrieves the body of a URL.
pub trait Fetch: Send + Sync {
    fn fetch_text(&self, url: &Url) -> impl Future<Output = Result<String, FetchError>> + Send;

    /// The body as bytes, for binary downloads such as zip archives.
    fn fetch_bytes(&self, url: &Url) -> impl Future<Output = Result<Vec<u8>, FetchError>> + Send {
        async move { self.fetch_text(url).await.map(String::into_bytes) }
    }
}

#[derive(Debug, Clone)]
pub struct PoliteClientConfig {
    pub user_agent: String,
    /// The product token matched against robots.txt `User-agent` lines. `None` skips
    /// robots.txt, for tests against local servers only.
    pub robots_agent: Option<String>,
    /// Minimum spacing between requests to the same host.
    pub min_interval: Duration,
    /// Per-host overrides of `min_interval`, for sites that ask for gentler crawling.
    pub host_intervals: HashMap<String, Duration>,
    pub max_retries: u32,
    pub base_backoff: Duration,
    /// Upper bound on any single wait, including server-requested `Retry-After`.
    pub max_backoff: Duration,
    /// How long to wait for a connection, and then for each chunk of a response.
    /// There is no limit on a whole download: MoneyPuck's files run to 130 MB.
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
                " (hockey chart builder; obeys robots.txt)"
            )
            .to_owned(),
            robots_agent: Some("iceplot".to_owned()),
            min_interval: Duration::from_secs(2),
            // Sites ask for longer spacing in robots.txt (NST asks for 240 seconds);
            // these are floors on top of that, for sites that ask some other way.
            host_intervals: HashMap::new(),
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
    /// Each origin's robots.txt, read once per client.
    robots: Mutex<HashMap<String, Robots>>,
}

impl PoliteClient {
    pub fn new(config: PoliteClientConfig) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .user_agent(&config.user_agent)
            .connect_timeout(config.timeout)
            .read_timeout(config.timeout)
            .build()?;
        Ok(Self {
            http,
            config,
            next_slot: Mutex::new(HashMap::new()),
            robots: Mutex::new(HashMap::new()),
        })
    }

    /// The spacing this client keeps between requests to the URL's host.
    fn interval(&self, url: &Url, robots: &Robots) -> Duration {
        let configured = url
            .host_str()
            .and_then(|host| self.config.host_intervals.get(host))
            .copied()
            .unwrap_or(self.config.min_interval);
        robots
            .crawl_delay()
            .map_or(configured, |delay| delay.max(configured))
    }

    /// The robots.txt rules for the URL's origin, read on first contact. A missing
    /// robots.txt (any 4xx) allows everything; one that cannot be read (5xx or no
    /// answer) allows nothing until a later request reads it, as RFC 9309 asks.
    async fn robots(&self, url: &Url) -> Robots {
        let Some(agent) = &self.config.robots_agent else {
            return Robots::allow_all();
        };
        let origin = url.origin().ascii_serialization();
        if let Some(robots) = self.robots.lock().await.get(&origin) {
            return robots.clone();
        }
        let Ok(robots_url) = url.join("/robots.txt") else {
            return Robots::disallow_all();
        };
        let robots = match self
            .get(
                &robots_url,
                self.interval(&robots_url, &Robots::allow_all()),
            )
            .await
        {
            Ok(body) => Robots::parse(&String::from_utf8_lossy(&body), agent),
            Err(FetchError::Status { status, .. } | FetchError::Blocked { status, .. })
                if (400..500).contains(&status) =>
            {
                Robots::allow_all()
            }
            Err(error) => {
                tracing::warn!(%origin, %error, "robots.txt unreadable; not crawling this site for now");
                return Robots::disallow_all();
            }
        };
        if let Some(delay) = robots.crawl_delay() {
            tracing::info!(%origin, ?delay, "robots.txt asks for a crawl delay");
        }
        self.robots.lock().await.insert(origin, robots.clone());
        robots
    }

    /// Reserves the next free slot for the URL's host and sleeps until it arrives.
    async fn wait_turn(&self, url: &Url, interval: Duration) {
        let host = url.host_str().unwrap_or_default().to_owned();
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

    async fn read_cache(&self, url: &Url) -> Option<Vec<u8>> {
        let path = self.cache_path(url)?;
        let meta = tokio::fs::metadata(&path).await.ok()?;
        let age = SystemTime::now()
            .duration_since(meta.modified().ok()?)
            .unwrap_or_default();
        if age > self.config.cache_ttl {
            return None;
        }
        tokio::fs::read(&path).await.ok()
    }

    async fn write_cache(&self, url: &Url, body: &[u8]) -> Result<(), FetchError> {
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

    /// Fetches a URL the site's robots.txt allows, keeping to its crawl delay.
    async fn fetch_allowed(&self, url: &Url) -> Result<Vec<u8>, FetchError> {
        let robots = self.robots(url).await;
        let path = match url.query() {
            Some(query) => format!("{}?{query}", url.path()),
            None => url.path().to_owned(),
        };
        if !robots.allows(&path) {
            return Err(FetchError::Disallowed { url: url.clone() });
        }
        self.get(url, self.interval(url, &robots)).await
    }

    /// One GET with spacing and retries; robots.txt is the caller's business.
    async fn get(&self, url: &Url, interval: Duration) -> Result<Vec<u8>, FetchError> {
        let mut attempt = 0;
        loop {
            self.wait_turn(url, interval).await;
            tracing::debug!(%url, attempt, "fetching");
            let outcome = self.http.get(url.clone()).send().await;
            let (retryable, retry_after, error) = match outcome {
                Ok(response) if response.status().is_success() => {
                    match response.bytes().await {
                        Ok(body) => return Ok(body.to_vec()),
                        // A download cut off part way is worth another try.
                        Err(e) => (
                            true,
                            None,
                            FetchError::Network {
                                url: url.clone(),
                                message: e.to_string(),
                            },
                        ),
                    }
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
        let bytes = self.fetch_bytes(url).await?;
        // Every source serves UTF-8; a stray bad byte should not sink a whole season.
        Ok(String::from_utf8(bytes)
            .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
    }

    async fn fetch_bytes(&self, url: &Url) -> Result<Vec<u8>, FetchError> {
        if let Some(body) = self.read_cache(url).await {
            tracing::debug!(%url, "cache hit");
            return Ok(body);
        }
        let body = self.fetch_allowed(url).await?;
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

    #[tokio::test]
    async fn refuses_paths_robots_txt_disallows_and_reads_it_once() {
        let server = MockServer::start().await;
        Mock::given(path("/robots.txt"))
            .respond_with(ResponseTemplate::new(200).set_body_string(
                "User-agent: *\nDisallow: /private\n\nUser-agent: iceplot\nDisallow: /game.php\n",
            ))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(path("/game.php"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;
        Mock::given(path("/teams.php"))
            .respond_with(ResponseTemplate::new(200).set_body_string("teams"))
            .mount(&server)
            .await;
        let client = PoliteClient::new(fast_config()).unwrap();
        let err = client
            .fetch_text(&url(&server, "/game.php?game=1"))
            .await
            .unwrap_err();
        assert!(matches!(err, FetchError::Disallowed { .. }), "{err}");
        // Our own group applies, not the wildcard one.
        assert_eq!(
            client
                .fetch_text(&url(&server, "/teams.php"))
                .await
                .unwrap(),
            "teams"
        );
        assert!(
            client
                .fetch_text(&url(&server, "/private"))
                .await
                .is_err_and(|e| matches!(e, FetchError::Status { status: 404, .. }))
        );
    }

    #[tokio::test]
    async fn keeps_to_the_crawl_delay_robots_txt_asks_for() {
        let server = MockServer::start().await;
        Mock::given(path("/robots.txt"))
            .respond_with(
                ResponseTemplate::new(200).set_body_string("User-agent: *\nCrawl-delay: 0.15\n"),
            )
            .mount(&server)
            .await;
        Mock::given(path("/page"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let client = PoliteClient::new(fast_config()).unwrap();
        let started = std::time::Instant::now();
        for _ in 0..3 {
            client.fetch_text(&url(&server, "/page")).await.unwrap();
        }
        // Robots, then three pages: the second and third each wait 150 ms.
        assert!(
            started.elapsed() >= Duration::from_millis(300),
            "{:?}",
            started.elapsed()
        );
    }

    #[tokio::test]
    async fn crawls_nothing_while_robots_txt_cannot_be_read() {
        let server = MockServer::start().await;
        Mock::given(path("/robots.txt"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        Mock::given(path("/page"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;
        let client = PoliteClient::new(PoliteClientConfig {
            max_retries: 0,
            ..fast_config()
        })
        .unwrap();
        let err = client.fetch_text(&url(&server, "/page")).await.unwrap_err();
        assert!(matches!(err, FetchError::Disallowed { .. }), "{err}");
    }

    #[tokio::test]
    async fn downloads_binary_bodies_intact() {
        let server = MockServer::start().await;
        let zip_header = vec![0x50, 0x4b, 0x03, 0x04, 0xff, 0x00, 0xfe];
        Mock::given(path("/a.zip"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(zip_header.clone()))
            .mount(&server)
            .await;
        let dir = tempfile::tempdir().unwrap();
        let client = PoliteClient::new(PoliteClientConfig {
            cache_dir: Some(dir.path().to_owned()),
            ..fast_config()
        })
        .unwrap();
        let target = url(&server, "/a.zip");
        assert_eq!(client.fetch_bytes(&target).await.unwrap(), zip_header);
        // From the cache, still byte for byte.
        assert_eq!(client.fetch_bytes(&target).await.unwrap(), zip_header);
        // Text callers get the invalid bytes replaced rather than an error.
        assert!(client.fetch_text(&target).await.unwrap().starts_with("PK"));
    }
}
