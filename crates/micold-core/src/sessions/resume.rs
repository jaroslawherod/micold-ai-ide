//! The startup resume plan (#2383, FR-010, research D7): which sessions a restarted daemon
//! launches now, queues behind the memory gate and cap, or gives up on. Pure: no clock, no files.

use crate::platform::memory::{
    cap, threshold_mib, MemorySnapshot, DEFAULT_PER_UNIT_MIB, DEFAULT_RESERVE_MIB,
};
use crate::sessions::session::{Session, SessionId, SessionLifecycle};

/// What the sweep does with each candidate session, in the order it should act.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResumePlan {
    /// Launch these now.
    pub start_now: Vec<SessionId>,
    /// Queue these as `WaitingForMemory`; the sweep plans again on the next sampler tick.
    pub wait: Vec<SessionId>,
    /// Settle these `Failed`: they spent `max_attempts` launches (research D7).
    pub give_up: Vec<SessionId>,
}

/// The reason a session that spent its resume budget settles `Failed` with.
#[must_use]
pub fn give_up_reason(max_attempts: u8) -> String {
    format!("Gave up after {max_attempts} resume attempts after daemon restarts.")
}

/// Whether the sweep considers `session`: it was running, the user did not stop it (that clears
/// `was_running`), it is not archived and it has a recorded conversation to resume (the startup
/// presentation made it `InterruptedResumable`, or an earlier plan queued it `WaitingForMemory`).
#[must_use]
pub fn is_candidate(session: &Session) -> bool {
    session.was_running
        && !session.archived
        && matches!(
            session.lifecycle,
            SessionLifecycle::InterruptedResumable | SessionLifecycle::WaitingForMemory
        )
}

/// Plan the resume of `sessions`, oldest session id first.
///
/// A candidate with `resume_attempts >= max_attempts` is `give_up`, so exactly `max_attempts`
/// launches happen and the next restart gives up. Without `oom_lost` (a normal restart) every
/// other candidate is `start_now`; so it is when no cgroup `snapshot` exists. After an `oom_kill`
/// at most one is admitted per plan, and only while `available >= threshold` and the live
/// sessions in `sessions` are under the cap; the rest `wait` and the caller plans again on the
/// next sample, when the admitted one counts as live and has used its memory.
#[must_use]
pub fn plan_resume(
    sessions: &[Session],
    snapshot: Option<&MemorySnapshot>,
    oom_lost: bool,
    max_attempts: u8,
) -> ResumePlan {
    let mut candidates: Vec<&Session> = sessions.iter().filter(|s| is_candidate(s)).collect();
    candidates.sort_by_key(|s| s.id);
    let mut plan = ResumePlan::default();
    let live = sessions.iter().filter(|s| s.lifecycle.is_live()).count() as u64;
    let mut admitted_one = false;
    for session in candidates {
        if session.resume_attempts >= max_attempts {
            plan.give_up.push(session.id);
            continue;
        }
        let Some(snapshot) = snapshot.filter(|_| oom_lost) else {
            plan.start_now.push(session.id);
            continue;
        };
        let fits = snapshot.available_mib >= threshold_mib(snapshot.limit_mib)
            && live
                < cap(
                    snapshot.limit_mib,
                    DEFAULT_RESERVE_MIB,
                    DEFAULT_PER_UNIT_MIB,
                );
        if fits && !admitted_one {
            admitted_one = true;
            plan.start_now.push(session.id);
        } else {
            plan.wait.push(session.id);
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::memory::MemoryEvents;
    use crate::sessions::session::{AiCli, SessionLocation};

    fn session(n: u128, lifecycle: SessionLifecycle) -> Session {
        let mut s = Session::start_new(SessionLocation::Default, AiCli::ClaudeCode);
        s.id = SessionId::from_uuid(uuid::Uuid::from_u128(n));
        s.lifecycle = lifecycle;
        s.was_running = true;
        s
    }

    fn resumable(n: u128) -> Session {
        session(n, SessionLifecycle::InterruptedResumable)
    }

    fn snap(available_mib: u64) -> MemorySnapshot {
        MemorySnapshot {
            limit_mib: 6144,
            current_mib: 6144 - available_mib,
            reclaimable_mib: 0,
            available_mib,
            percent_used: 50,
            events: MemoryEvents::default(),
            taken_at: 0,
        }
    }

    fn ids(ns: &[u128]) -> Vec<SessionId> {
        ns.iter()
            .map(|n| SessionId::from_uuid(uuid::Uuid::from_u128(*n)))
            .collect()
    }

    #[test]
    fn a_normal_restart_starts_everything_oldest_id_first() {
        let sessions = [resumable(3), resumable(1), resumable(2)];
        let plan = plan_resume(&sessions, Some(&snap(100)), false, 3);
        assert_eq!(plan.start_now, ids(&[1, 2, 3]));
        assert!(plan.wait.is_empty() && plan.give_up.is_empty());
    }

    #[test]
    fn no_cgroup_starts_everything_even_after_an_oom_flag() {
        let sessions = [resumable(1), resumable(2)];
        let plan = plan_resume(&sessions, None, true, 3);
        assert_eq!(plan.start_now, ids(&[1, 2]));
    }

    #[test]
    fn exactly_max_launches_then_give_up() {
        let mut spent = resumable(1);
        spent.resume_attempts = 3;
        let mut last = resumable(2);
        last.resume_attempts = 2;
        let plan = plan_resume(&[spent, last], None, false, 3);
        assert_eq!(plan.give_up, ids(&[1]));
        assert_eq!(plan.start_now, ids(&[2]));
    }

    #[test]
    fn an_overridden_max_takes_effect() {
        let mut one = resumable(1);
        one.resume_attempts = 1;
        assert_eq!(
            plan_resume(&[one.clone()], None, false, 1).give_up,
            ids(&[1])
        );
        assert_eq!(plan_resume(&[one], None, false, 2).start_now, ids(&[1]));
    }

    #[test]
    fn user_stopped_archived_and_unresumable_sessions_are_left_alone() {
        let mut stopped = resumable(1);
        stopped.was_running = false;
        let mut archived = resumable(2);
        archived.archived = true;
        let idle = session(3, SessionLifecycle::Idle);
        let plan = plan_resume(&[stopped, archived, idle], None, false, 3);
        assert_eq!(plan, ResumePlan::default());
    }

    #[test]
    fn after_an_oom_kill_one_is_admitted_per_plan_and_the_rest_wait() {
        let sessions = [resumable(1), resumable(2), resumable(3)];
        let plan = plan_resume(&sessions, Some(&snap(4000)), true, 3);
        assert_eq!(plan.start_now, ids(&[1]));
        assert_eq!(plan.wait, ids(&[2, 3]));
    }

    #[test]
    fn after_an_oom_kill_nothing_starts_below_the_threshold() {
        let sessions = [resumable(1)];
        let plan = plan_resume(&sessions, Some(&snap(1000)), true, 3);
        assert_eq!(plan.wait, ids(&[1]));
        assert!(plan.start_now.is_empty());
    }

    #[test]
    fn after_an_oom_kill_nothing_starts_at_the_cap() {
        // 6144 MiB: cap is 3.
        let sessions = [
            session(10, SessionLifecycle::Running),
            session(11, SessionLifecycle::Starting),
            session(12, SessionLifecycle::Running),
            session(1, SessionLifecycle::WaitingForMemory),
        ];
        let plan = plan_resume(&sessions, Some(&snap(4000)), true, 3);
        assert_eq!(plan.wait, ids(&[1]));
    }

    #[test]
    fn a_waiting_session_is_planned_again() {
        let sessions = [session(1, SessionLifecycle::WaitingForMemory)];
        let plan = plan_resume(&sessions, Some(&snap(4000)), true, 3);
        assert_eq!(plan.start_now, ids(&[1]));
    }

    #[test]
    fn the_give_up_reason_names_the_budget() {
        assert_eq!(
            give_up_reason(3),
            "Gave up after 3 resume attempts after daemon restarts."
        );
    }
}
