//! The unit restart ladder, stuck detection, and the reset preconditions (#2286 M9, M10).
//!
//! Pure decisions only: the daemon's `supervise_exit` stays the one crash counter (it owns
//! `--resume`), and this module adds what it lacks for a unit: a backoff before each resume, the
//! per-unit failure count with its breaker, and the wedged-but-up rules. Callers persist the
//! returned [`Ladder`] on the unit row and carry out the returned action.

/// Seconds to wait before the k-th resume (k from 1); the last value caps later ones.
pub const BACKOFF_SECS: [i64; 5] = [10, 30, 90, 270, 600];
/// Failures that open the breaker (the same number as the core `MAX_RESTART_ATTEMPTS`).
pub const BREAKER: u8 = 3;
/// Default silence, in seconds, before a live unit counts as stuck (15 min, per template).
pub const STUCK_AFTER_SECS: i64 = 15 * 60;
/// Default share of the context window, in percent, that raises `context_full`.
pub const CONTEXT_FULL_PERCENT: u64 = 90;

/// Why a unit's process is not doing its work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LadderCause {
    /// The process exited unexpectedly.
    Exited,
    /// The process stayed up but silent for two `stuck_after` windows.
    Stuck,
    /// The resume was refused because the branch base is stale; not the unit's fault.
    StaleBase,
    /// The process was ended by a rollout or restart the unit did not cause (a template image
    /// patch rolling every instance, #2819): it is not the unit's failure and spends nothing.
    Rollout,
}

impl LadderCause {
    /// The stable code kept with a failure and sent in `escalated`, so a failed unit says why.
    pub fn code(self) -> &'static str {
        match self {
            Self::Exited => "unit.exited",
            Self::Stuck => "unit.stuck",
            Self::StaleBase => "unit.stale_base",
            Self::Rollout => "unit.rollout",
        }
    }

    /// Whether this cause is the unit's own failure and counts on the ladder.
    pub fn counts(self) -> bool {
        matches!(self, Self::Exited | Self::Stuck)
    }
}

/// The ladder state kept on the unit row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ladder {
    /// Failures counted in the current series.
    pub failures: u8,
    /// Unix seconds before which the unit must not be resumed.
    pub next_retry_at: Option<i64>,
    /// The cause of the last counted failure; kept when the breaker opens, so `failed` never
    /// loses why (#2819: a failure must keep its cause).
    pub last_cause: Option<LadderCause>,
}

/// What to do after a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LadderStep {
    /// Resume the same conversation, same attempt, at `at` (unix seconds).
    Resume {
        /// When the resume may run.
        at: i64,
    },
    /// The breaker opened: mark the unit `failed` and send one `escalated` message.
    Fail,
    /// Nothing counted (stale base): leave the unit as it is.
    Ignore,
}

/// Seconds of backoff before the `failure`-th resume (1-based).
pub fn backoff(failure: u8) -> i64 {
    let index = usize::from(failure.max(1)) - 1;
    BACKOFF_SECS[index.min(BACKOFF_SECS.len() - 1)]
}

/// The next ladder state and action after a failure for `cause`, with `breaker` failures allowed
/// (pass [`BREAKER`]; raising it reaches the 270 and 600 s steps without code).
pub fn ladder_step(
    ladder: Ladder,
    cause: LadderCause,
    now: i64,
    breaker: u8,
) -> (Ladder, LadderStep) {
    if !cause.counts() {
        return (ladder, LadderStep::Ignore);
    }
    let failures = ladder.failures.saturating_add(1);
    if failures >= breaker {
        let next = Ladder {
            failures,
            next_retry_at: None,
            last_cause: Some(cause),
        };
        return (next, LadderStep::Fail);
    }
    let at = now.saturating_add(backoff(failures));
    let next = Ladder {
        failures,
        next_retry_at: Some(at),
        last_cause: Some(cause),
    };
    (next, LadderStep::Resume { at })
}

/// The ladder after the unit stayed up for the stability window: the counter clears.
pub fn stable(_ladder: Ladder) -> Ladder {
    Ladder::default()
}

/// A request to restart a unit whose process is up is refused (M23).
pub fn refuse_restart_while_alive(process_up: bool) -> Result<(), &'static str> {
    if process_up {
        Err("unit_alive")
    } else {
        Ok(())
    }
}

/// What the daemon reports about a live session (the stuck and context inputs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivityReport {
    /// Tokens in the context now, when known.
    pub context_tokens: Option<u64>,
    /// The size of the context window.
    pub context_window: u64,
    /// Unix seconds of the last output or tool event.
    pub last_activity_at: i64,
    /// Whether a question from this unit is open.
    pub open_question: bool,
    /// The unit is parked: idle on purpose (waiting on CI), neither exited nor stuck.
    pub parked: bool,
}

/// What the orchestrator does with a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityVerdict {
    /// Nothing to do.
    Healthy,
    /// The unit is parked: no stuck, no restart, no context check.
    Parked,
    /// Send the coordinator a `stuck` event.
    Stuck,
    /// Silent for a second window since `stuck`: count a failure, kill, then resume.
    Restart,
    /// Send the coordinator a `context_full` event.
    ContextFull,
}

/// Judge `report` at `now`. `stuck_sent_at` is when `stuck` was last emitted for the current
/// silence, if it was.
pub fn assess(
    report: &ActivityReport,
    now: i64,
    stuck_after: i64,
    stuck_sent_at: Option<i64>,
) -> ActivityVerdict {
    if report.parked {
        return ActivityVerdict::Parked;
    }
    let silent = now.saturating_sub(report.last_activity_at);
    if !report.open_question && silent > stuck_after {
        return match stuck_sent_at {
            Some(sent) if now.saturating_sub(sent) >= stuck_after => ActivityVerdict::Restart,
            Some(_) => ActivityVerdict::Healthy,
            None => ActivityVerdict::Stuck,
        };
    }
    match report.context_tokens {
        Some(tokens)
            if report.context_window > 0
                && tokens.saturating_mul(100) > report.context_window * CONTEXT_FULL_PERCENT =>
        {
            ActivityVerdict::ContextFull
        }
        _ => ActivityVerdict::Healthy,
    }
}

/// What is known of a unit since it fell silent (#3230 research R8).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SilenceFacts {
    /// Whether the unit runs.
    pub runs: bool,
    /// Whether it is parked.
    pub parked: bool,
    /// Unix seconds at which its session was last seen ended or started again.
    pub ended_at: Option<i64>,
    /// Unix seconds of its last activity.
    pub active_at: Option<i64>,
}

/// Whether the silence that began at `since` is over, so that a `stuck` of it is out of date (FR-014):
/// the unit does not run or is parked, or its session ended or it was active after `since`.
pub fn silence_over(since: i64, facts: SilenceFacts) -> bool {
    let ended = facts.ended_at.is_some_and(|at| at > since);
    let active = facts.active_at.is_some_and(|at| active_after(at, since));
    !facts.runs || facts.parked || ended || active
}

/// How far two reports of one instant of activity can differ, in seconds: a daemon says when it was
/// from its clock and the time since, each cut to whole seconds.
const ACTIVITY_JITTER_SECS: i64 = 1;

/// Whether a last activity reported as `at` is one after that reported as `since` (#3349).
pub fn active_after(at: i64, since: i64) -> bool {
    at > since.saturating_add(ACTIVITY_JITTER_SECS)
}

/// What the orchestrator knows when asked to reset a unit (M10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResetFacts {
    /// The caller is the coordinator that owns the unit.
    pub caller_is_coordinator: bool,
    /// The unit is owned by that coordinator.
    pub owned: bool,
    /// There are unmerged commits that are not pushed.
    pub unpushed_unmerged: bool,
    /// An answer was given but not yet delivered to the unit.
    pub answer_unsent: bool,
}

/// The first failed reset precondition as a refusal code.
pub fn check_reset(facts: &ResetFacts) -> Result<(), &'static str> {
    if !facts.caller_is_coordinator || !facts.owned {
        Err("not_owner")
    } else if facts.unpushed_unmerged {
        Err("unpushed_work")
    } else if facts.answer_unsent {
        Err("answer_pending")
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_silence_is_over_once_the_unit_goes_on_or_is_gone() {
        use super::{silence_over, SilenceFacts};
        let silent = SilenceFacts {
            runs: true,
            active_at: Some(100),
            ..SilenceFacts::default()
        };
        assert!(!silence_over(100, silent));
        for over in [
            SilenceFacts {
                runs: false,
                ..silent
            },
            SilenceFacts {
                parked: true,
                ..silent
            },
            SilenceFacts {
                ended_at: Some(101),
                ..silent
            },
            SilenceFacts {
                active_at: Some(102),
                ..silent
            },
        ] {
            assert!(silence_over(100, over), "{over:?}");
        }
        let earlier = SilenceFacts {
            ended_at: Some(100),
            ..silent
        };
        assert!(
            !silence_over(100, earlier),
            "ended before this silence began"
        );
        // One instant of activity is reported as this second or the next.
        let jitter = SilenceFacts {
            active_at: Some(101),
            ..silent
        };
        assert!(!silence_over(100, jitter), "the same activity, read again");
    }

    use super::*;

    #[test]
    fn backoff_follows_the_table_and_caps() {
        let got: Vec<i64> = (1..=7).map(backoff).collect();
        assert_eq!(got, [10, 30, 90, 270, 600, 600, 600]);
        assert_eq!(backoff(0), 10);
    }

    #[test]
    fn first_failure_resumes_after_ten_seconds() {
        let (l, step) = ladder_step(Ladder::default(), LadderCause::Exited, 1000, BREAKER);
        assert_eq!(step, LadderStep::Resume { at: 1010 });
        assert_eq!(l.failures, 1);
        assert_eq!(l.next_retry_at, Some(1010));
    }

    #[test]
    fn third_failure_opens_the_breaker() {
        let (l, _) = ladder_step(Ladder::default(), LadderCause::Exited, 0, BREAKER);
        let (l, step) = ladder_step(l, LadderCause::Stuck, 50, BREAKER);
        assert_eq!(step, LadderStep::Resume { at: 80 });
        let (l, step) = ladder_step(l, LadderCause::Exited, 100, BREAKER);
        assert_eq!(step, LadderStep::Fail);
        assert_eq!((l.failures, l.next_retry_at), (3, None));
    }

    #[test]
    fn a_raised_breaker_reaches_the_long_steps() {
        let mut l = Ladder::default();
        let mut last = LadderStep::Ignore;
        for _ in 0..5 {
            (l, last) = ladder_step(l, LadderCause::Exited, 0, 6);
        }
        assert_eq!(last, LadderStep::Resume { at: 600 });
    }

    #[test]
    fn a_rollout_spends_no_attempt_and_a_failure_keeps_its_cause() {
        let mut l = Ladder::default();
        for _ in 0..5 {
            let (next, step) = ladder_step(l, LadderCause::Rollout, 0, BREAKER);
            assert_eq!((next, step), (l, LadderStep::Ignore));
            l = next;
        }
        let (l, _) = ladder_step(l, LadderCause::Exited, 0, BREAKER);
        let (l, _) = ladder_step(l, LadderCause::Rollout, 5, BREAKER);
        let (l, _) = ladder_step(l, LadderCause::Stuck, 9, BREAKER);
        let (l, step) = ladder_step(l, LadderCause::Exited, 20, BREAKER);
        assert_eq!(step, LadderStep::Fail);
        assert_eq!(l.last_cause.map(LadderCause::code), Some("unit.exited"));
    }

    #[test]
    fn a_stale_base_counts_nothing() {
        let before = Ladder {
            failures: 2,
            next_retry_at: Some(5),
            last_cause: Some(LadderCause::Exited),
        };
        let (after, step) = ladder_step(before, LadderCause::StaleBase, 9, BREAKER);
        assert_eq!((after, step), (before, LadderStep::Ignore));
    }

    #[test]
    fn stability_clears_the_counter() {
        let l = Ladder {
            failures: 2,
            next_retry_at: Some(1),
            last_cause: Some(LadderCause::Stuck),
        };
        assert_eq!(stable(l), Ladder::default());
    }

    #[test]
    fn restart_of_a_live_unit_is_refused() {
        assert_eq!(refuse_restart_while_alive(true), Err("unit_alive"));
        assert_eq!(refuse_restart_while_alive(false), Ok(()));
    }

    fn report(last: i64, tokens: Option<u64>, question: bool) -> ActivityReport {
        ActivityReport {
            context_tokens: tokens,
            context_window: 200_000,
            last_activity_at: last,
            open_question: question,
            parked: false,
        }
    }

    #[test]
    fn a_parked_unit_is_never_stuck_restarted_or_context_full() {
        let mut r = report(0, Some(199_000), false);
        r.parked = true;
        for stuck_sent in [None, Some(1)] {
            assert_eq!(assess(&r, 99_999, 900, stuck_sent), ActivityVerdict::Parked);
        }
        r.parked = false;
        assert_eq!(assess(&r, 99_999, 900, None), ActivityVerdict::Stuck);
    }

    #[test]
    fn silence_past_the_window_is_stuck_then_restart() {
        let r = report(0, None, false);
        assert_eq!(assess(&r, 100, 900, None), ActivityVerdict::Healthy);
        assert_eq!(assess(&r, 901, 900, None), ActivityVerdict::Stuck);
        assert_eq!(assess(&r, 1000, 900, Some(901)), ActivityVerdict::Healthy);
        assert_eq!(assess(&r, 1801, 900, Some(901)), ActivityVerdict::Restart);
    }

    #[test]
    fn an_open_question_is_never_stuck() {
        let r = report(0, None, true);
        assert_eq!(assess(&r, 99_999, 900, None), ActivityVerdict::Healthy);
    }

    #[test]
    fn context_over_ninety_percent_is_full() {
        assert_eq!(
            assess(&report(0, Some(180_000), false), 1, 900, None),
            ActivityVerdict::Healthy
        );
        assert_eq!(
            assess(&report(0, Some(180_001), false), 1, 900, None),
            ActivityVerdict::ContextFull
        );
        let mut r = report(0, Some(1), false);
        r.context_window = 0;
        assert_eq!(assess(&r, 1, 900, None), ActivityVerdict::Healthy);
    }

    #[test]
    fn reset_refuses_each_failed_precondition() {
        let ok = ResetFacts {
            caller_is_coordinator: true,
            owned: true,
            unpushed_unmerged: false,
            answer_unsent: false,
        };
        assert_eq!(check_reset(&ok), Ok(()));
        assert_eq!(
            check_reset(&ResetFacts {
                caller_is_coordinator: false,
                ..ok
            }),
            Err("not_owner")
        );
        assert_eq!(
            check_reset(&ResetFacts { owned: false, ..ok }),
            Err("not_owner")
        );
        assert_eq!(
            check_reset(&ResetFacts {
                unpushed_unmerged: true,
                ..ok
            }),
            Err("unpushed_work")
        );
        assert_eq!(
            check_reset(&ResetFacts {
                answer_unsent: true,
                ..ok
            }),
            Err("answer_pending")
        );
    }
}
