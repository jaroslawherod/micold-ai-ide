//! The daemon's report of its own headroom to its orchestrator (#2452, M17 of #2286).
//!
//! A daemon whose verdict listed `daemon-facts/1` sends one `ClientMsg::DaemonFacts` right after
//! the link is confirmed, then when the structural part of the figures changes (at most once per
//! `min_interval`), and at least every `interval`. `available_mib` and `load1` move every second
//! and only ride the periodic report.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::platform::state::DaemonState;

use micold_core::fleet::facts::{DaemonFacts, StructuralKey, FACTS_INTERVAL, FACTS_MIN_INTERVAL};

/// How often a daemon reports; tests shorten both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FactsTiming {
    /// The longest between two reports.
    pub interval: Duration,
    /// The least between two reports sent for a change.
    pub min_interval: Duration,
}

impl Default for FactsTiming {
    fn default() -> Self {
        Self {
            interval: FACTS_INTERVAL,
            min_interval: FACTS_MIN_INTERVAL,
        }
    }
}

/// When a daemon sends its report: pure, so a test drives it with a manual clock.
#[derive(Debug)]
pub struct SendRule {
    timing: FactsTiming,
    /// When the last report went and what its structure was; none before the first.
    last: Option<(Instant, StructuralKey)>,
}

impl SendRule {
    #[must_use]
    pub fn new(timing: FactsTiming) -> Self {
        Self { timing, last: None }
    }

    /// Whether `facts` go now, as of `now`; records nothing, so a report that could not be queued
    /// stays due.
    #[must_use]
    pub fn peek(&self, now: Instant, facts: &DaemonFacts) -> bool {
        let key = facts.structural_key();
        match self.last {
            None => true,
            Some((sent, last_key)) => {
                let since = now.saturating_duration_since(sent);
                since >= self.timing.interval
                    || (key != last_key && since >= self.timing.min_interval)
            }
        }
    }

    /// Records `facts` as sent at `now`.
    pub fn sent(&mut self, now: Instant, facts: &DaemonFacts) {
        self.last = Some((now, facts.structural_key()));
    }

    /// `peek`, then `sent` when it is due.
    pub fn due(&mut self, now: Instant, facts: &DaemonFacts) -> bool {
        let go = self.peek(now, facts);
        if go {
            self.sent(now, facts);
        }
        go
    }
}

/// One link's report loop: its rule, its clock and the state it reads.
pub struct Reporter {
    rule: SendRule,
    state: Arc<DaemonState>,
    ticker: tokio::time::Interval,
}

impl Reporter {
    #[must_use]
    pub fn new(timing: FactsTiming, state: Arc<DaemonState>) -> Self {
        // Checked as often as a change may be sent; the first tick is at once, which is the
        // report right after the link is confirmed.
        let mut ticker = tokio::time::interval(timing.min_interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        Self {
            rule: SendRule::new(timing),
            state,
            ticker,
        }
    }

    /// Resolves at the next moment a report may be due.
    pub async fn tick(&mut self) {
        self.ticker.tick().await;
    }

    /// The report to send now, if the rule says one is due. Call [`Self::sent`] once it is queued.
    pub fn due(&self) -> Option<DaemonFacts> {
        let facts = crate::fleet::facts_readings::facts(&self.state);
        self.rule.peek(Instant::now(), &facts).then_some(facts)
    }

    /// `facts` went out: the rule counts them from now.
    pub fn sent(&mut self, facts: &DaemonFacts) {
        self.rule.sent(Instant::now(), facts);
    }
}

#[cfg(test)]
mod tests {
    use micold_core::fleet::facts::MemoryFigures;

    use super::*;

    fn facts() -> DaemonFacts {
        DaemonFacts {
            memory: Some(MemoryFigures {
                limit_mib: 6144,
                available_mib: 4000,
            }),
            live_workers: 1,
            live_coordinators: 0,
            worker_cap: Some(3),
            memory_floor_mib: Some(1536),
            load_limit: 4.0,
            load1: Some(0.5),
            cores: 4,
            git_author: false,
            measured: Default::default(),
            worker: Default::default(),
        }
    }

    #[test]
    fn the_default_timing_is_the_contract_one() {
        let timing = FactsTiming::default();
        assert_eq!(timing.interval, Duration::from_secs(10));
        assert_eq!(timing.min_interval, Duration::from_secs(1));
    }

    fn after(t0: Instant, millis: u64) -> Instant {
        t0 + Duration::from_millis(millis)
    }

    #[test]
    fn the_first_report_goes_at_confirm() {
        let mut rule = SendRule::new(FactsTiming::default());
        assert!(rule.due(Instant::now(), &facts()));
    }

    #[test]
    fn a_role_count_change_goes_after_the_minimum_interval_and_not_before() {
        let t0 = Instant::now();
        let mut rule = SendRule::new(FactsTiming::default());
        assert!(rule.due(t0, &facts()));
        let mut more = facts();
        more.live_workers += 1;
        assert!(!rule.due(after(t0, 500), &more), "too soon");
        assert!(!rule.due(after(t0, 999), &more), "still too soon");
        assert!(rule.due(after(t0, 1000), &more), "at the minimum interval");
        assert!(!rule.due(after(t0, 1500), &more), "nothing changed since");
    }

    #[test]
    fn a_change_of_available_memory_or_load_alone_does_not_send() {
        let t0 = Instant::now();
        let mut rule = SendRule::new(FactsTiming::default());
        assert!(rule.due(t0, &facts()));
        let mut moved = facts();
        moved.memory = Some(MemoryFigures {
            limit_mib: 6144,
            available_mib: 10,
        });
        moved.load1 = Some(3.9);
        assert!(!rule.due(after(t0, 5000), &moved));
    }

    #[test]
    fn a_report_goes_at_least_every_interval_with_the_new_figures() {
        let t0 = Instant::now();
        let mut rule = SendRule::new(FactsTiming::default());
        assert!(rule.due(t0, &facts()));
        assert!(!rule.due(after(t0, 9999), &facts()));
        assert!(rule.due(after(t0, 10_000), &facts()));
        assert!(!rule.due(after(t0, 19_999), &facts()));
        assert!(rule.due(after(t0, 20_000), &facts()));
    }
}
