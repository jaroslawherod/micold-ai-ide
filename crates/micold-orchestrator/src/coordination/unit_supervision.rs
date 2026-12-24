//! The orchestrator side of a unit's restart ladder (#2286 M9, M10): the per-unit ladder rows, the
//! `escalated`, `stuck` and `context_full` events, and the reset and cleanup actions.
//!
//! The decisions are `micold_core::coordination::unit_ladder`; this keeps the state and turns a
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

use micold_core::coordination::unit::{StoredUnit, UnitState};
use micold_core::platform::protocol::messages::{ActivitySignal, SessionSummary, WireLifecycle};
use micold_core::sessions::structured::model::ModelChoice;

use super::messages::{store_event_for, MessageEnv};
use micold_core::coordination::unit_ladder::{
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

/// The context window, in tokens, of the model a session runs: the CLI's default 200k, or 1M for a
/// `[1m]` model id. Unknown models get the default.
fn context_window_of(model: Option<&str>) -> u64 {
    match model {
        Some(m) if m.contains("[1m]") => 1_000_000,
        _ => 200_000,
    }
}

/// The `context_full` detail: the tokens against the window, saying so when the context truly
/// exceeds it.
fn context_full_body(tokens: u64, window: u64) -> String {
    if tokens > window {
        format!("{tokens} of {window} tokens (over the window)")
    } else {
        format!("{tokens} of {window} tokens")
    }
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
    /// The CLI's compactions already told to the coordinator (#2891).
    compactions_told: u32,
    generation: u64,
    /// Idle on purpose (waiting on CI): not laddered, not stuck.
    parked: bool,
    /// The process exited while parked; laddered on unpark.
    exited_while_parked: bool,
    /// Unix seconds of the last unpark; activity before it does not count as silence.
    unparked_at: Option<i64>,
}

/// The ladder rows of the units this orchestrator supervises.
pub struct UnitSupervisor {
    rows: Mutex<HashMap<String, Row>>,
    breaker: u8,
    stuck_after: i64,
}

impl Default for UnitSupervisor {
    /// The silent window is [`STUCK_AFTER_SECS`], or `MICOLD_UNIT_STUCK_AFTER_SECS` seconds when
    /// that is set to a positive number (a test cluster's short window).
    fn default() -> Self {
        let window = std::env::var("MICOLD_UNIT_STUCK_AFTER_SECS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(STUCK_AFTER_SECS);
        Self::new(BREAKER, window)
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
        if row.parked {
            row.exited_while_parked |= cause.counts();
            return UnitAction::None;
        }
        let (next, step) = ladder_step(row.ladder, cause, now, self.breaker);
        row.ladder = next;
        row.stuck_sent_at = None;
        match step {
            LadderStep::Resume { at } => UnitAction::Resume { at },
            LadderStep::Ignore => UnitAction::None,
            LadderStep::Fail => UnitAction::Fail(escalated(unit, &next)),
        }
    }

    /// Park or unpark `unit` (see [`Self::park`], [`Self::unpark`]).
    pub fn set_parked(&self, unit: &str, parked: bool, now: i64) -> UnitAction {
        let pending = {
            let mut rows = self.rows();
            let row = rows.entry(unit.to_owned()).or_default();
            if row.parked == parked {
                return UnitAction::None;
            }
            row.parked = parked;
            row.stuck_sent_at = None;
            if parked {
                return UnitAction::None;
            }
            row.unparked_at = Some(now);
            std::mem::take(&mut row.exited_while_parked)
        };
        if pending {
            self.on_exit(unit, LadderCause::Exited, now)
        } else {
            UnitAction::None
        }
    }

    /// Park `unit`: an exit is recorded but not laddered, and stuck detection skips it.
    pub fn park(&self, unit: &str) {
        self.set_parked(unit, true, 0);
    }

    /// Unpark `unit` at `now`: the idle clock restarts, and an exit seen while parked is laddered
    /// now (the returned action).
    pub fn unpark(&self, unit: &str, now: i64) -> UnitAction {
        self.set_parked(unit, false, now)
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
            let mut report = *report;
            report.parked |= row.parked;
            report.last_activity_at = report
                .last_activity_at
                .max(row.unparked_at.unwrap_or(i64::MIN));
            if now.saturating_sub(report.last_activity_at) <= self.stuck_after {
                row.stuck_sent_at = None;
            }
            assess(&report, now, self.stuck_after, row.stuck_sent_at)
        };
        match verdict {
            ActivityVerdict::Healthy | ActivityVerdict::Parked => UnitAction::None,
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
                    // The compactions told so far are part of the id: a fill after a compaction is news,
                    // and an id already stored would drop it.
                    request_id: format!(
                        "{unit}:context_full:{}:{}",
                        row.generation, row.compactions_told
                    ),
                    subject: format!("{unit} context is nearly full"),
                    body: context_full_body(
                        report.context_tokens.unwrap_or(0),
                        report.context_window,
                    ),
                })
            }
        }
    }

    /// The session's compaction count rose (#2891): one `compacted` event per rise, and
    /// `context_full` is armed again, as the context is small now.
    fn on_compactions(&self, unit: &str, count: u32) -> Option<UnitEvent> {
        let mut rows = self.rows();
        let row = rows.entry(unit.to_owned()).or_default();
        if count <= row.compactions_told {
            return None;
        }
        row.compactions_told = count;
        row.context_full_sent = false;
        Some(UnitEvent {
            event_type: "compacted",
            request_id: format!("{unit}:compacted:{}:{count}", row.generation),
            subject: format!("{unit} compacted its context and went on"),
            body: format!("the worker's CLI compacted its context ({count} so far this run)"),
        })
    }

    /// The live path (#2286 M9): one session summary the watch read from `daemon`. A summary of a
    /// session that is no `running` unit's is ignored. A restart the daemon began feeds the ladder
    /// an exit; a give-up fails the unit and sends its one `escalated`; a running session's last
    /// activity feeds the stuck rule. Returns the action taken for a test or a log.
    ///
    /// The daemon already owns the crash counter and the resume (and backoff), so a `Resume` is not
    /// acted on here, and `KillAndResume` has no kill channel to the daemon yet. `context_tokens`
    /// is the daemon's structured usage report, so a nearly full context raises `context_full`.
    pub fn observe(
        &self,
        env: &MessageEnv<'_>,
        daemon: &str,
        summary: &SessionSummary,
    ) -> UnitAction {
        let Ok(units) = env.units.units() else {
            return UnitAction::None;
        };
        let session = summary.id.0.to_string();
        let Some(unit) = units.iter().find(|u| is_live_unit_of(u, daemon, &session)) else {
            if matches!(
                summary.lifecycle,
                WireLifecycle::Restarting { .. } | WireLifecycle::Failed { .. }
            ) {
                tracing::info!(
                    daemon,
                    session,
                    "unit supervision: a crashing session is no live unit's"
                );
            }
            return UnitAction::None;
        };
        let key = unit.record.id.to_string();
        if matches!(
            summary.lifecycle,
            WireLifecycle::Restarting { .. } | WireLifecycle::Failed { .. }
        ) {
            tracing::info!(unit = %key, session, lifecycle = ?summary.lifecycle, "unit supervision: observed");
        }
        // The row is the truth: a boot starts with no unit parked here (#2814 FR-031).
        self.set_parked(&key, unit.is_parked(), env.now);
        if unit.is_parked() {
            return UnitAction::None;
        }
        let action = match &summary.lifecycle {
            WireLifecycle::Restarting { attempts } => self.catch_up(&key, *attempts, env.now),
            WireLifecycle::Failed { .. } => self.catch_up(&key, u8::MAX, env.now),
            WireLifecycle::Running => match summary.last_activity_at {
                Some(last_activity_at) => {
                    if let Some(event) = self.on_compactions(&key, summary.compactions) {
                        UnitAction::Emit(event)
                    } else {
                        let report = ActivityReport {
                            context_tokens: summary.context_tokens,
                            context_window: context_window_of(match &summary.model {
                                ModelChoice::Named(name) => Some(name.as_str()),
                                ModelChoice::Default => None,
                            }),
                            last_activity_at,
                            open_question: summary.paused_on_user
                                || summary.activity == ActivitySignal::AwaitingInput,
                            parked: false,
                        };
                        self.on_report(&key, &report, env.now)
                    }
                }
                None => UnitAction::None,
            },
            _ => UnitAction::None,
        };
        let coordinator = unit.record.coordinator.to_string();
        match &action {
            UnitAction::Fail(e) | UnitAction::Emit(e) => {
                if matches!(action, UnitAction::Fail(_)) {
                    let _ = env.units.set_state(&unit.record.id, UnitState::Failed);
                }
                let _ = store_event_for(
                    env,
                    &coordinator,
                    None,
                    Some(&key),
                    &e.request_id,
                    e.event_type,
                    &e.subject,
                    &e.body,
                );
            }
            _ => {}
        }
        action
    }

    /// Count the daemon's exits not yet on the ladder: `attempts` of them (all up to the breaker
    /// when `attempts` is `u8::MAX`, a give-up). The last action decides.
    fn catch_up(&self, key: &str, attempts: u8, now: i64) -> UnitAction {
        let mut action = UnitAction::None;
        while self.ladder(key).failures < attempts.min(self.breaker)
            && !matches!(action, UnitAction::Fail(_))
        {
            action = self.on_exit(key, LadderCause::Exited, now);
        }
        action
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
        row.compactions_told = 0;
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

fn is_live_unit_of(unit: &StoredUnit, daemon: &str, session: &str) -> bool {
    unit.record.state == UnitState::Running
        && unit.daemon == daemon
        && unit.session_id.as_deref() == Some(session)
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

    #[test]
    fn a_one_million_model_has_a_one_million_window() {
        assert_eq!(context_window_of(None), 200_000);
        assert_eq!(context_window_of(Some("sonnet")), 200_000);
        assert_eq!(context_window_of(Some("opus[1m]")), 1_000_000);
    }

    #[test]
    fn context_full_says_so_only_when_the_context_exceeds_the_window() {
        assert_eq!(
            context_full_body(190_000, 200_000),
            "190000 of 200000 tokens"
        );
        assert_eq!(
            context_full_body(287_978, 200_000),
            "287978 of 200000 tokens (over the window)"
        );
    }

    fn report(last: i64) -> ActivityReport {
        ActivityReport {
            context_tokens: None,
            context_window: 200_000,
            last_activity_at: last,
            open_question: false,
            parked: false,
        }
    }

    #[test]
    fn parked_silence_is_never_stuck_and_an_exit_spends_nothing() {
        let s = UnitSupervisor::new(BREAKER, 60);
        s.park("u");
        assert_eq!(s.on_report("u", &report(0), 15 * 60 + 1), UnitAction::None);
        assert_eq!(s.on_report("u", &report(0), 99_999), UnitAction::None);
        for _ in 0..5 {
            assert_eq!(s.on_exit("u", LadderCause::Exited, 5), UnitAction::None);
        }
        assert_eq!(s.ladder("u").failures, 0);
    }

    #[test]
    fn unpark_resets_the_idle_clock_and_ladders_a_parked_exit() {
        let s = UnitSupervisor::new(BREAKER, 60);
        s.park("u");
        s.on_exit("u", LadderCause::Exited, 5);
        assert_eq!(s.unpark("u", 1000), UnitAction::Resume { at: 1010 });
        assert_eq!(s.ladder("u").failures, 1);
        assert_eq!(s.on_report("u", &report(0), 1030), UnitAction::None);
        assert!(matches!(
            s.on_report("u", &report(0), 1061),
            UnitAction::Emit(_)
        ));
    }

    #[test]
    fn a_never_parked_unit_unparks_to_nothing() {
        let s = UnitSupervisor::default();
        assert_eq!(s.unpark("u", 9), UnitAction::None);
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

    mod live {
        use super::*;
        use crate::fleet::watch::tests::summary;
        use micold_core::coordination::message::MemoryMessageStore;
        use micold_core::coordination::message::MessageStore;
        use micold_core::coordination::unit::NewUnit;
        use micold_core::fleet::store::MemoryUnitStore;
        use micold_core::fleet::store::UnitStore;
        use micold_core::sessions::session::{SessionId, SessionLabel};

        struct Rig {
            messages: MemoryMessageStore,
            units: MemoryUnitStore,
            sup: UnitSupervisor,
            id: SessionId,
        }

        fn rig() -> Rig {
            let units = MemoryUnitStore::default();
            let id = SessionId(uuid::Uuid::new_v4());
            let new = NewUnit::new("p", "w", "d1")
                .unwrap()
                .with_session(id.0.to_string());
            units.start_unit(new).unwrap();
            Rig {
                messages: MemoryMessageStore::default(),
                units,
                sup: UnitSupervisor::new(BREAKER, 60),
                id,
            }
        }

        impl Rig {
            fn observe(
                &self,
                daemon: &str,
                lifecycle: WireLifecycle,
                last: Option<i64>,
                now: i64,
            ) -> UnitAction {
                let env = MessageEnv {
                    messages: &self.messages,
                    units: &self.units,
                    now,
                };
                let mut s = summary(self.id, SessionLabel::Pending);
                s.lifecycle = lifecycle;
                s.last_activity_at = last;
                self.sup.observe(&env, daemon, &s)
            }
            fn observe_context(&self, tokens: Option<u64>, now: i64) -> UnitAction {
                let env = MessageEnv {
                    messages: &self.messages,
                    units: &self.units,
                    now,
                };
                let mut s = summary(self.id, SessionLabel::Pending);
                s.lifecycle = WireLifecycle::Running;
                s.last_activity_at = Some(now);
                s.context_tokens = tokens;
                self.sup.observe(&env, "d1", &s)
            }
            fn observe_compactions(
                &self,
                tokens: Option<u64>,
                compactions: u32,
                now: i64,
            ) -> UnitAction {
                let env = MessageEnv {
                    messages: &self.messages,
                    units: &self.units,
                    now,
                };
                let mut s = summary(self.id, SessionLabel::Pending);
                s.lifecycle = WireLifecycle::Running;
                s.last_activity_at = Some(now);
                s.context_tokens = tokens;
                s.compactions = compactions;
                self.sup.observe(&env, "d1", &s)
            }
            fn state(&self) -> UnitState {
                self.units.units().unwrap()[0].record.state
            }
            fn events(&self) -> usize {
                self.messages.list_all().unwrap().len()
            }
        }

        /// The real path: the daemon pushes each restart and the give-up as a catalog row, one
        /// summary after another, never a `Failed` that skips the ladder.
        #[test]
        fn restarts_then_a_give_up_fail_the_unit_with_one_escalated_naming_the_cause() {
            let r = rig();
            r.observe("d1", WireLifecycle::Restarting { attempts: 1 }, None, 100);
            r.observe("d1", WireLifecycle::Restarting { attempts: 2 }, None, 130);
            assert_eq!(r.state(), UnitState::Running);
            let failed = WireLifecycle::Failed {
                reason: "crash loop".into(),
                attempts: 3,
            };
            assert!(matches!(
                r.observe("d1", failed, None, 200),
                UnitAction::Fail(_)
            ));
            assert_eq!(r.state(), UnitState::Failed);
            let events = r.messages.list_all().unwrap();
            assert_eq!(events.len(), 1);
            assert!(format!("{events:?}").contains("unit.exited"), "{events:?}");
        }

        #[test]
        fn a_running_session_over_ninety_percent_of_its_window_raises_context_full_once() {
            let r = rig();
            assert_eq!(r.observe_context(Some(100_000), 10), UnitAction::None);
            assert_eq!(r.observe_context(None, 11), UnitAction::None);
            assert!(matches!(
                r.observe_context(Some(185_000), 12),
                UnitAction::Emit(_)
            ));
            assert_eq!(r.events(), 1);
            assert_eq!(r.observe_context(Some(190_000), 13), UnitAction::None);
            assert_eq!(r.events(), 1);
        }

        /// #2891: a compaction is told to the coordinator once, and re-arms `context_full` so a
        /// later fill raises it again.
        #[test]
        fn a_compaction_is_reported_once_and_rearms_context_full() {
            let r = rig();
            assert!(matches!(
                r.observe_compactions(Some(185_000), 0, 10),
                UnitAction::Emit(_)
            ));
            assert_eq!(
                r.observe_compactions(Some(185_000), 0, 11),
                UnitAction::None
            );
            let UnitAction::Emit(event) = r.observe_compactions(Some(30_000), 1, 12) else {
                panic!("a compaction must be reported");
            };
            assert_eq!(event.event_type, "compacted");
            assert!(event.subject.contains("compacted"), "{}", event.subject);
            assert_eq!(r.observe_compactions(Some(31_000), 1, 13), UnitAction::None);
            assert!(matches!(
                r.observe_compactions(Some(185_000), 1, 14),
                UnitAction::Emit(e) if e.event_type == "context_full"
            ));
            assert!(matches!(
                r.observe_compactions(Some(40_000), 2, 15),
                UnitAction::Emit(e) if e.event_type == "compacted"
            ));
            assert_eq!(r.events(), 4);
        }

        #[test]
        fn a_named_one_million_model_widens_the_window() {
            let r = rig();
            let env = MessageEnv {
                messages: &r.messages,
                units: &r.units,
                now: 10,
            };
            let mut s = summary(r.id, SessionLabel::Pending);
            s.lifecycle = WireLifecycle::Running;
            s.last_activity_at = Some(10);
            s.model = ModelChoice::Named(
                micold_core::sessions::structured::model::ModelName::parse("opus[1m]").unwrap(),
            );
            s.context_tokens = Some(500_000);
            assert_eq!(r.sup.observe(&env, "d1", &s), UnitAction::None);
            s.context_tokens = Some(950_000);
            assert!(matches!(r.sup.observe(&env, "d1", &s), UnitAction::Emit(_)));
        }

        #[test]
        fn a_give_up_fails_the_unit_with_one_escalated() {
            let r = rig();
            let failed = || WireLifecycle::Failed {
                reason: "x".into(),
                attempts: 3,
            };
            assert!(matches!(
                r.observe("d1", failed(), None, 100),
                UnitAction::Fail(_)
            ));
            assert_eq!(r.state(), UnitState::Failed);
            assert_eq!(r.events(), 1);
        }

        #[test]
        fn restarts_feed_the_ladder_and_a_rollout_does_not() {
            let r = rig();
            let a = r.observe("d1", WireLifecycle::Restarting { attempts: 2 }, None, 5);
            assert_eq!(a, UnitAction::Resume { at: 35 });
            assert_eq!(
                r.sup
                    .ladder(&r.units.units().unwrap()[0].record.id.to_string())
                    .failures,
                2
            );
            // A rollout leaves the daemon at no spent attempt: the ladder is not moved.
            let r = rig();
            assert_eq!(
                r.observe("d1", WireLifecycle::Restarting { attempts: 0 }, None, 5),
                UnitAction::None
            );
            assert_eq!(r.state(), UnitState::Running);
        }

        #[test]
        fn silence_sends_stuck_and_another_daemon_or_session_is_ignored() {
            let r = rig();
            assert_eq!(
                r.observe("d1", WireLifecycle::Running, Some(0), 30),
                UnitAction::None
            );
            assert!(matches!(
                r.observe("d1", WireLifecycle::Running, Some(0), 61),
                UnitAction::Emit(_)
            ));
            assert_eq!(r.events(), 1);
            assert_eq!(
                r.observe("d2", WireLifecycle::Running, Some(0), 200),
                UnitAction::None
            );
            assert_eq!(
                r.observe("d1", WireLifecycle::Running, None, 200),
                UnitAction::None
            );
            assert_eq!(
                r.observe("d1", WireLifecycle::Idle, Some(0), 200),
                UnitAction::None
            );
        }
    }

    #[test]
    fn a_live_unit_refuses_a_restart() {
        let s = UnitSupervisor::default();
        assert_eq!(s.restart_requested(true), Err("unit_alive"));
        assert_eq!(s.restart_requested(false), Ok(()));
    }
}
