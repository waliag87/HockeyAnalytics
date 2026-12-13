//! A small fixed-window rate limiter for sign-in and sign-up attempts.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Allows `limit` attempts per key in each `window`. Keys are cheap strings such as
/// `ip:203.0.113.9` or `user:sam`. Memory is bounded: stale windows are dropped once
/// the table grows past `MAX_KEYS`.
#[derive(Debug)]
pub struct RateLimiter {
    limit: u32,
    window: Duration,
    windows: Mutex<HashMap<String, (Instant, u32)>>,
}

const MAX_KEYS: usize = 10_000;

impl RateLimiter {
    pub fn new(limit: u32, window: Duration) -> Self {
        Self {
            limit,
            window,
            windows: Mutex::new(HashMap::new()),
        }
    }

    /// Counts an attempt. `Err(seconds)` means the key is over its limit and may try
    /// again after that many seconds.
    pub fn hit(&self, key: &str) -> Result<(), u64> {
        self.hit_at(key, Instant::now())
    }

    fn hit_at(&self, key: &str, now: Instant) -> Result<(), u64> {
        let mut windows = self
            .windows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if windows.len() >= MAX_KEYS {
            let window = self.window;
            windows.retain(|_, (start, _)| now.duration_since(*start) < window);
        }
        let entry = windows.entry(key.to_owned()).or_insert((now, 0));
        if now.duration_since(entry.0) >= self.window {
            *entry = (now, 0);
        }
        if entry.1 >= self.limit {
            let left = self.window.saturating_sub(now.duration_since(entry.0));
            return Err(left.as_secs().max(1));
        }
        entry.1 += 1;
        Ok(())
    }

    /// Forgets a key, for example after a successful sign-in.
    pub fn reset(&self, key: &str) {
        self.windows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_up_to_the_limit_then_reports_the_wait() {
        let limiter = RateLimiter::new(2, Duration::from_secs(60));
        let t0 = Instant::now();
        assert_eq!(limiter.hit_at("k", t0), Ok(()));
        assert_eq!(limiter.hit_at("k", t0), Ok(()));
        assert_eq!(limiter.hit_at("k", t0 + Duration::from_secs(15)), Err(45));
        // Other keys are independent.
        assert_eq!(limiter.hit_at("other", t0), Ok(()));
    }

    #[test]
    fn a_new_window_starts_fresh() {
        let limiter = RateLimiter::new(1, Duration::from_secs(60));
        let t0 = Instant::now();
        assert_eq!(limiter.hit_at("k", t0), Ok(()));
        assert!(limiter.hit_at("k", t0).is_err());
        assert_eq!(limiter.hit_at("k", t0 + Duration::from_secs(60)), Ok(()));
    }

    #[test]
    fn reset_clears_a_key() {
        let limiter = RateLimiter::new(1, Duration::from_secs(60));
        assert_eq!(limiter.hit("k"), Ok(()));
        assert!(limiter.hit("k").is_err());
        limiter.reset("k");
        assert_eq!(limiter.hit("k"), Ok(()));
    }

    #[test]
    fn never_asks_for_a_zero_second_wait() {
        let limiter = RateLimiter::new(1, Duration::from_millis(500));
        let t0 = Instant::now();
        assert_eq!(limiter.hit_at("k", t0), Ok(()));
        assert_eq!(limiter.hit_at("k", t0), Err(1));
    }
}
