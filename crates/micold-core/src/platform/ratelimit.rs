//! A sliding-window rate limiter (#1733, FR-017 core): at most `limit` hits per key in any
//! `window`. Time is passed in (milliseconds from any monotone origin), so tests drive a fake
//! clock. The map is bounded: a key whose hits all left the window is dropped, and when the map is
//! still full the oldest key is evicted.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::time::Duration;

/// How many keys one limiter tracks at most.
pub const MAX_KEYS: usize = 4096;

/// Refused: try again after `retry_after`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limited {
    /// How long until the oldest hit in the window leaves it.
    pub retry_after: Duration,
}

/// At most `limit` hits per key per `window`.
#[derive(Debug)]
pub struct RateLimiter<K> {
    limit: usize,
    window_ms: u64,
    hits: HashMap<K, VecDeque<u64>>,
}

impl<K: Hash + Eq + Clone> RateLimiter<K> {
    /// A limiter allowing `limit` hits per `window`.
    pub fn new(limit: usize, window: Duration) -> Self {
        Self {
            limit,
            window_ms: u64::try_from(window.as_millis()).unwrap_or(u64::MAX),
            hits: HashMap::new(),
        }
    }

    /// Count a hit of `key` at `now_ms`; refused when the key already used its `limit` in the
    /// window. A refused hit is not counted.
    pub fn hit(&mut self, key: &K, now_ms: u64) -> Result<(), Limited> {
        let window = self.window_ms;
        if !self.hits.contains_key(key) && self.hits.len() >= MAX_KEYS {
            self.evict(now_ms);
        }
        let queue = self.hits.entry(key.clone()).or_default();
        while queue
            .front()
            .is_some_and(|&at| now_ms.saturating_sub(at) >= window)
        {
            queue.pop_front();
        }
        if queue.len() >= self.limit {
            let oldest = queue.front().copied().unwrap_or(now_ms);
            let wait = window.saturating_sub(now_ms.saturating_sub(oldest));
            return Err(Limited {
                retry_after: Duration::from_millis(wait.max(1)),
            });
        }
        queue.push_back(now_ms);
        Ok(())
    }

    /// How many keys are tracked.
    pub fn tracked(&self) -> usize {
        self.hits.len()
    }

    fn evict(&mut self, now_ms: u64) {
        let window = self.window_ms;
        self.hits.retain(|_, queue| {
            queue
                .back()
                .is_some_and(|&at| now_ms.saturating_sub(at) < window)
        });
        if self.hits.len() >= MAX_KEYS {
            let oldest = self
                .hits
                .iter()
                .min_by_key(|(_, queue)| queue.back().copied().unwrap_or(0))
                .map(|(key, _)| key.clone());
            if let Some(key) = oldest {
                self.hits.remove(&key);
            }
        }
    }
}

impl<K: Hash + Eq + Clone> super::limits::KeyedLimiter<K> for RateLimiter<K> {
    fn hit(&mut self, key: &K, now_ms: u64) -> Result<(), Limited> {
        Self::hit(self, key, now_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    #[test]
    fn the_hit_over_the_limit_is_refused_with_the_time_left() {
        let mut limiter = RateLimiter::new(2, MINUTE);
        assert!(limiter.hit(&"a", 0).is_ok());
        assert!(limiter.hit(&"a", 10_000).is_ok());
        let limited = limiter.hit(&"a", 20_000).unwrap_err();
        assert_eq!(limited.retry_after, Duration::from_secs(40));
    }

    #[test]
    fn a_key_is_limited_alone() {
        let mut limiter = RateLimiter::new(1, MINUTE);
        assert!(limiter.hit(&"a", 0).is_ok());
        assert!(limiter.hit(&"a", 1).is_err());
        assert!(limiter.hit(&"b", 1).is_ok());
    }

    #[test]
    fn hits_leave_the_window() {
        let mut limiter = RateLimiter::new(1, MINUTE);
        assert!(limiter.hit(&"a", 0).is_ok());
        assert!(limiter.hit(&"a", 59_999).is_err());
        assert!(limiter.hit(&"a", 60_000).is_ok());
    }

    #[test]
    fn a_refused_hit_is_not_counted() {
        let mut limiter = RateLimiter::new(1, MINUTE);
        assert!(limiter.hit(&"a", 0).is_ok());
        for at in 1..50 {
            assert!(limiter.hit(&"a", at * 1000).is_err());
        }
        assert!(limiter.hit(&"a", 60_000).is_ok());
    }

    #[test]
    fn the_map_stays_bounded() {
        let mut limiter = RateLimiter::new(1, MINUTE);
        for key in 0..(MAX_KEYS as u64 + 100) {
            assert!(limiter.hit(&key, key).is_ok());
        }
        assert!(limiter.tracked() <= MAX_KEYS);
    }
}
