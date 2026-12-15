//! Rate limits and bandwidth caps of the orchestrator (#1742): token buckets for requests and
//! bytes, kept pure (time is passed in) so they are tested exactly. Filled by milestones M2 and M3.

use std::num::NonZeroU32;
use std::time::Duration;

use serde::Deserialize;

pub use super::ratelimit::Limited;

/// A configured limit (FR-006): a positive rate, or explicitly off. Zero is never a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    /// No limit: modelled as no bucket at all, never as an infinite rate.
    Off,
    /// At most this many per unit of time.
    On(NonZeroU32),
}

/// A limit as the file writes it: a number or a word, checked by [`Limit::parse`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum RawLimit {
    /// A number, positive to be valid.
    Number(i64),
    /// A word; only `"off"` is valid.
    Text(String),
}

impl Limit {
    /// The limit `raw` gives for `key`: a positive integer is `On`, `"off"` is `Off`; anything
    /// else is an error naming the key (FR-006).
    pub fn parse(key: &str, raw: &RawLimit) -> Result<Self, String> {
        match raw {
            RawLimit::Text(word) if word == "off" => Ok(Self::Off),
            RawLimit::Number(n) => u32::try_from(*n)
                .ok()
                .and_then(NonZeroU32::new)
                .map(Self::On)
                .ok_or_else(|| format!("{key} = {n}: a limit is a positive integer or \"off\"")),
            RawLimit::Text(word) => Err(format!(
                "{key} = {word:?}: a limit is a positive integer or \"off\""
            )),
        }
    }
}

/// Thousandths of a token: the bucket counts in these so a refill of `rate` tokens per second is
/// exactly `rate` of them per millisecond, with no float rounding at a boundary.
const MILLI: u64 = 1000;

/// A token bucket of `capacity` tokens refilled at `rate` per second; one request takes one token.
#[derive(Debug, Clone)]
pub struct TokenBucket {
    /// The most it holds, in thousandths of a token.
    capacity: u64,
    /// Tokens per second, which is thousandths of a token per millisecond.
    refill_per_sec: u64,
    /// What it holds now, in thousandths of a token.
    tokens: u64,
    last_ms: u64,
}

impl TokenBucket {
    /// A full bucket of `burst` tokens refilled at `rate` per second, its clock at `now_ms`.
    pub fn new(rate: NonZeroU32, burst: NonZeroU32, now_ms: u64) -> Self {
        let capacity = u64::from(burst.get()) * MILLI;
        Self {
            capacity,
            refill_per_sec: u64::from(rate.get()),
            tokens: capacity,
            last_ms: now_ms,
        }
    }

    /// Take one token at `now_ms`; refused with the time until a token is free when empty. A
    /// refused request takes nothing.
    pub fn try_take(&mut self, now_ms: u64) -> Result<(), Limited> {
        let elapsed = now_ms.saturating_sub(self.last_ms);
        self.tokens = self
            .tokens
            .saturating_add(elapsed.saturating_mul(self.refill_per_sec))
            .min(self.capacity);
        self.last_ms = self.last_ms.max(now_ms);
        if self.tokens >= MILLI {
            self.tokens -= MILLI;
            return Ok(());
        }
        let wait_ms = (MILLI - self.tokens).div_ceil(self.refill_per_sec);
        Err(Limited {
            retry_after: Duration::from_millis(wait_ms),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 10;
    const BURST: u32 = 5;
    /// One token refills in `1000 / RATE` ms.
    const ONE_TOKEN_MS: u64 = 1000 / RATE as u64;

    fn nz(n: u32) -> NonZeroU32 {
        NonZeroU32::new(n).unwrap()
    }

    fn bucket() -> TokenBucket {
        TokenBucket::new(nz(RATE), nz(BURST), 0)
    }

    #[test]
    fn a_positive_integer_is_on_and_off_is_off() {
        assert_eq!(
            Limit::parse("k", &RawLimit::Number(20)),
            Ok(Limit::On(nz(20))),
            "a positive integer is that limit"
        );
        assert_eq!(
            Limit::parse("k", &RawLimit::Text("off".to_owned())),
            Ok(Limit::Off),
            "\"off\" disables the limit explicitly"
        );
    }

    #[test]
    fn zero_negative_and_other_words_fail_naming_the_key() {
        const KEY: &str = "limits.session_requests_per_second";
        for raw in [
            RawLimit::Number(0),
            RawLimit::Number(-3),
            RawLimit::Number(i64::from(u32::MAX) + 1),
            RawLimit::Text("fast".to_owned()),
        ] {
            let error =
                Limit::parse(KEY, &raw).expect_err("only a positive integer or off is a limit");
            assert!(error.contains(KEY), "the error names the key: {error}");
        }
    }

    #[test]
    fn a_full_bucket_admits_its_burst_at_once_and_refuses_the_next() {
        let mut bucket = bucket();
        for n in 0..BURST {
            assert!(
                bucket.try_take(0).is_ok(),
                "request {n} of the burst is admitted"
            );
        }
        assert_eq!(
            bucket.try_take(0),
            Err(Limited {
                retry_after: Duration::from_millis(ONE_TOKEN_MS)
            }),
            "the next is refused with the time until one token refills"
        );
    }

    #[test]
    fn one_token_refills_after_one_over_the_rate() {
        let mut bucket = bucket();
        for _ in 0..BURST {
            bucket.try_take(0).unwrap();
        }
        assert!(
            bucket.try_take(ONE_TOKEN_MS - 1).is_err(),
            "not refilled yet"
        );
        assert!(bucket.try_take(ONE_TOKEN_MS).is_ok(), "one token is back");
        assert!(bucket.try_take(ONE_TOKEN_MS).is_err(), "and only one");
    }

    #[test]
    fn the_burst_is_back_after_a_full_window_and_never_more() {
        let mut bucket = bucket();
        for _ in 0..BURST {
            bucket.try_take(0).unwrap();
        }
        let later = 10 * ONE_TOKEN_MS * u64::from(BURST);
        for n in 0..BURST {
            assert!(
                bucket.try_take(later).is_ok(),
                "request {n} of the refilled burst"
            );
        }
        assert!(
            bucket.try_take(later).is_err(),
            "a long idle refills to the burst, not past it"
        );
    }
}
