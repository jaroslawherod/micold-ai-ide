//! The listener's bounded retry (FR-017): 5 s, 10 s, 20 s between attempts, at most five.

use std::time::Duration;

/// Attempts before an instance is `Failed`.
pub const MAX_ATTEMPTS: u32 = 5;
const FIRST: Duration = Duration::from_secs(5);
const LONGEST: Duration = Duration::from_secs(20);

/// The wait before attempt `attempt + 1`, after `attempt` failed ones (1-based).
pub fn backoff(attempt: u32) -> Duration {
    let doublings = attempt.saturating_sub(1).min(8);
    (FIRST * 2u32.pow(doublings)).min(LONGEST)
}

/// Whether `attempts` failed attempts used up the bound.
pub fn exhausted(attempts: u32) -> bool {
    attempts >= MAX_ATTEMPTS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_doubles_from_five_seconds_up_to_twenty() {
        let secs: Vec<u64> = (0..=6).map(|a| backoff(a).as_secs()).collect();
        assert_eq!(secs, [5, 5, 10, 20, 20, 20, 20]);
        assert_eq!(backoff(u32::MAX).as_secs(), 20);
    }

    #[test]
    fn five_failed_attempts_are_the_cap() {
        assert!(!exhausted(4));
        assert!(exhausted(5));
        assert!(exhausted(6));
    }
}
