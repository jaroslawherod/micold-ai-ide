//! The orchestrator side of a unit's restart ladder (#2286 M9, M10): the per-unit ladder rows, the
//! `escalated`, `stuck` and `context_full` events, and the reset and cleanup actions.
//!
//! The decisions are `micold_core::orchestrator::unit_ladder`; this keeps the state and turns a
//! decision into an action. The daemon's `supervise_exit` stays the one crash counter that owns
//! `--resume`; the ladder adds the backoff before it and the unit-level breaker.
//!
//! Stub, until M5-M7 and M22 land: the rows live in memory (not on the unit row), the generation
//! is a counter here (no mailbox fencing), and nothing revokes a capability or credential.
//!
//! An exit the unit did not cause (a rollout, a template image patch rolling every instance,
//! #2819) is [`LadderCause::Rollout`]: it spends no attempt, so a rolled unit is not failed by it.
//! A failure keeps its cause in the `escalated` event.

use std::collections::HashMap;
use std::sync::Mutex;

use micold_core::orchestrator::unit_ladder::{
    assess, check_cleanup, check_reset, ladder_step, refuse_restart_while_alive, stable,
    ActivityReport, ActivityVerdict, CleanupFacts, Ladder, LadderCause, LadderStep, ResetFacts,
    BREAKER, STUCK_AFTER_SECS,
};

/// A runtime event for the coordinator's inbox, to store with `messages::store_event`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitEvent {
    /// `escalated`, `stuck` or `context_full`.
    pub event_type: &'static str,
    /// The transition key, so a replay stores nothing twice.
    pub request_id: String,
    /// One line.
    pub subject: String,
    /// The detail, naming the cause.
    pub body: String,
}

/// What to do after an exit or a report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitAction {
    /// Nothing.
    None,
    /// Resume the same conversation, same attempt, no sooner than `at` (unix seconds).
    Resume {
        /// When the resume may run.
        at: i64,
    },
    /// The breaker opened: mark the unit `failed` and store this one event.
    Fail(UnitEvent),
    /// Store this event only.
    Emit(UnitEvent),
    /// Count a failure for a second silent window: kill, then resume at `at`.
    KillAndResume {
        /// When the resume may run.
        at: i64,
    },
}

#[derive(Default)]
struct Row {
    ladder: Ladder,
    stuck_sent_at: Option<i64>,
    context_full_sent: bool,
    generation: u64,
}

/// The ladder rows of the units this orchestrator supervises.
pub struct UnitSupervisor {
    rows: Mutex<HashMap<String, Row>>,
    breaker: u8,
    stuck_after: i64,
}

impl Default for UnitSupervisor {
    fn default() -> Self {
        Self::new(BREAKER, STUCK_AFTER_SECS)
    }
}

impl UnitSupervisor {
    /// A supervisor with `breaker` failures allowed and `stuck_after` seconds of silence.
    pub fn new(breaker: u8, stuck_after: i64) -> Self {
        Self {
            rows: Mutex::default(),
            breaker,
            stuck_after,
        }
    }

    fn rows(&self) -> std::sync::MutexGuard<'_, HashMap<String, Row>> {
        self.rows.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The ladder of `unit` (a default one when it has none).
    pub fn ladder(&self, unit: &str) -> Ladder {
        self.rows().get(unit).map(|r| r.ladder).unwrap_or_default()
    }

    /// The unit's process ended for `cause` at `now`.
    pub fn on_exit(&self, unit: &str, cause: LadderCause, now: i64) -> UnitAction {
        let mut rows = self.rows();
        let row = rows.entry(unit.to_owned()).or_default();
        let (next, step) = ladder_step(row.ladder, cause, now, self.breaker);
        row.ladder = next;
        row.stuck_sent_at = None;
        match step {
            LadderStep::Resume { at } => UnitAction::Resume { at },
            LadderStep::Ignore => UnitAction::None,
            LadderStep::Fail => UnitAction::Fail(escalated(unit, &next)),
        }
    }

    /// The unit stayed up for the stability window: its counter clears.
    pub fn on_stable(&self, unit: &str) {
        if let Some(row) = self.rows().get_mut(unit) {
            row.ladder = stable(row.ladder);
        }
    }

    /// The daemon's report of a live unit, at `now`.
    pub fn on_report(&self, unit: &str, report: &ActivityReport, now: i64) -> UnitAction {
        let verdict = {
            let mut rows = self.rows();
            let row = rows.entry(unit.to_owned()).or_default();
            if now.saturating_sub(report.last_activity_at) <= self.stuck_after {
                row.stuck_sent_at = None;
            }
            assess(report, now, self.stuck_after, row.stuck_sent_at)
        };
        match verdict {
            ActivityVerdict::Healthy => UnitAction::None,
            ActivityVerdict::Stuck => {
                self.rows()
                    .entry(unit.to_owned())
                    .or_default()
                    .stuck_sent_at = Some(now);
                UnitAction::Emit(UnitEvent {
                    event_type: "stuck",
                    request_id: format!("{unit}:stuck:{}", report.last_activity_at),
                    subject: format!("{unit} is stuck"),
                    body: format!(
                        "no output or tool event for {} s and no open question",
                        now.saturating_sub(report.last_activity_at)
                    ),
                })
            }
            ActivityVerdict::Restart => match self.on_exit(unit, LadderCause::Stuck, now) {
                UnitAction::Resume { at } => UnitAction::KillAndResume { at },
                other => other,
            },
            ActivityVerdict::ContextFull => {
                let mut rows = self.rows();
                let row = rows.entry(unit.to_owned()).or_default();
                if std::mem::replace(&mut row.context_full_sent, true) {
                    return UnitAction::None;
                }
                UnitAction::Emit(UnitEvent {
                    event_type: "context_full",
                    request_id: format!("{unit}:context_full:{}", row.generation),
                    subject: format!("{unit} context is nearly full"),
                    body: format!(
                        "{} of {} tokens",
                        report.context_tokens.unwrap_or(0),
                        report.context_window
                    ),
                })
            }
        }
    }

    /// A request to restart `unit` while its process is up is refused (M23).
    pub fn restart_requested(&self, process_up: bool) -> Result<(), &'static str> {
        refuse_restart_while_alive(process_up)
    }

    /// Reset `unit`: the preconditions, then a new mailbox generation (returned; M22 will fence on
    /// it) and a cleared ladder. The caller re-injects the preamble and notifies the asker once.
    pub fn reset(&self, unit: &str, facts: &ResetFacts) -> Result<u64, &'static str> {
        check_reset(facts)?;
        let mut rows = self.rows();
        let row = rows.entry(unit.to_owned()).or_default();
        row.generation += 1;
        row.ladder = Ladder::default();
        row.stuck_sent_at = None;
        row.context_full_sent = false;
        Ok(row.generation)
    }

    /// The cleanup checks of M10; on `Ok` the caller deletes the worktree, releases the unit and
    /// revokes its capability. A refusal changes nothing, and the row is dropped only on `Ok`.
    pub fn cleanup(&self, unit: &str, facts: &CleanupFacts) -> Result<(), &'static str> {
        check_cleanup(facts)?;
        self.rows().remove(unit);
        Ok(())
    }
}

fn escalated(unit: &str, ladder: &Ladder) -> UnitEvent {
    let cause = ladder.last_cause.map_or("unit.unknown", LadderCause::code);
    UnitEvent {
        event_type: "escalated",
        request_id: format!("{unit}:escalated"),
        subject: format!("{unit} failed after {} failures", ladder.failures),
        body: format!("cause: {cause}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(last: i64) -> ActivityReport {
        ActivityReport {
            context_tokens: None,
            context_window: 200_000,
            last_activity_at: last,
            open_question: false,
        }
    }

    #[test]
    fn three_exits_fail_with_one_escalated_that_names_the_cause() {
        let s = UnitSupervisor::default();
        assert_eq!(
            s.on_exit("u", LadderCause::Exited, 100),
            UnitAction::Resume { at: 110 }
        );
        assert_eq!(
            s.on_exit("u", LadderCause::Exited, 200),
            UnitAction::Resume { at: 230 }
        );
        let UnitAction::Fail(event) = s.on_exit("u", LadderCause::Exited, 300) else {
            panic!("the third failure opens the breaker");
        };
        assert_eq!(event.event_type, "escalated");
        assert!(event.body.contains("unit.exited"), "{event:?}");
    }

    #[test]
    fn rollouts_and_a_stale_base_do_not_count() {
        let s = UnitSupervisor::default();
        for _ in 0..10 {
            assert_eq!(s.on_exit("u", LadderCause::Rollout, 0), UnitAction::None);
            assert_eq!(s.on_exit("u", LadderCause::StaleBase, 0), UnitAction::None);
        }
        assert_eq!(s.ladder("u").failures, 0);
    }

    #[test]
    fn a_stable_unit_starts_again_from_zero() {
        let s = UnitSupervisor::default();
        s.on_exit("u", LadderCause::Exited, 0);
        s.on_stable("u");
        assert_eq!(s.ladder("u"), Ladder::default());
    }

    #[test]
    fn silence_emits_stuck_once_then_a_second_window_restarts() {
        let s = UnitSupervisor::new(BREAKER, 60);
        assert_eq!(s.on_report("u", &report(0), 30), UnitAction::None);
        let UnitAction::Emit(e) = s.on_report("u", &report(0), 61) else {
            panic!("stuck");
        };
        assert_eq!(e.event_type, "stuck");
        assert_eq!(s.on_report("u", &report(0), 90), UnitAction::None);
        assert_eq!(
            s.on_report("u", &report(0), 125),
            UnitAction::KillAndResume { at: 135 }
        );
        assert_eq!(s.ladder("u").failures, 1);
    }

    #[test]
    fn context_full_is_sent_once_until_a_reset() {
        let s = UnitSupervisor::default();
        let mut r = report(100);
        r.context_tokens = Some(190_000);
        assert!(matches!(s.on_report("u", &r, 100), UnitAction::Emit(_)));
        assert_eq!(s.on_report("u", &r, 101), UnitAction::None);
    }

    #[test]
    fn reset_and_cleanup_refuse_with_a_code_and_change_nothing() {
        let s = UnitSupervisor::default();
        s.on_exit("u", LadderCause::Exited, 0);
        let mut facts = ResetFacts {
            caller_is_coordinator: true,
            owned: true,
            unpushed_unmerged: true,
            answer_unsent: false,
        };
        assert_eq!(s.reset("u", &facts), Err("unpushed_work"));
        assert_eq!(s.ladder("u").failures, 1);
        facts.unpushed_unmerged = false;
        assert_eq!(s.reset("u", &facts), Ok(1));
        assert_eq!(s.ladder("u"), Ladder::default());

        let mut c = CleanupFacts {
            pr_merged: false,
            done_received: true,
            succeeded: true,
            owned: true,
            clean: true,
            pushed: true,
        };
        assert_eq!(s.cleanup("u", &c), Err("pr_not_merged"));
        c.pr_merged = true;
        c.owned = false;
        assert_eq!(s.cleanup("u", &c), Err("not_owner"));
        c.owned = true;
        c.clean = false;
        assert_eq!(s.cleanup("u", &c), Err("worktree_dirty"));
        c.clean = true;
        assert_eq!(s.cleanup("u", &c), Ok(()));
    }

    #[test]
    fn a_live_unit_refuses_a_restart() {
        let s = UnitSupervisor::default();
        assert_eq!(s.restart_requested(true), Err("unit_alive"));
        assert_eq!(s.restart_requested(false), Ok(()));
    }
}
