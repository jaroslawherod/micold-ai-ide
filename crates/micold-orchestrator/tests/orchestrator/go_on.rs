//! A task that got its place in IMPLEMENT after a wait goes on, whatever became of the line that says
//! so (#2903, User Story 1): over the SQL stores of both dialects, the board and a directory in memory.

use micold_core::coordination::board::{Limits, Phase};
use micold_core::coordination::kanban::KanbanDefaults;
use micold_core::coordination::message::{MessageStore, StatePatch};
use micold_core::coordination::unit::UnitState;
use micold_core::fleet::store::UnitStore as _;
use micold_core::platform::client_api::messages::{Session, SessionState};
use micold_orchestrator::coordination::board::{advance, record_plan, Projects};
use micold_orchestrator::coordination::go_on::{look, GoOns};
use micold_orchestrator::coordination::messages::{store_worker_event, Pointer};
use micold_orchestrator::coordination::outbox::Outbox;
use micold_orchestrator::coordination::queue::boot;
use serde_json::json;

use super::board_sessions::{each as each_world, World, C};

struct Rig {
    w: World,
    go_ons: GoOns,
}

/// A worker of the board.
struct Worker {
    task: String,
    unit: String,
    session: String,
}

fn each(case: impl Fn(Rig)) {
    each_world(|w| {
        let rig = Rig {
            w,
            go_ons: GoOns::default(),
        };
        rig.places(1);
        case(rig);
    });
}

impl Rig {
    /// The limit of IMPLEMENT.
    fn places(&self, implement: u32) {
        let limits = Limits {
            plan: 3,
            implement,
            ..Limits::default()
        };
        self.w.queue.set_kanban(KanbanDefaults {
            limits,
            ..KanbanDefaults::default()
        });
    }

    fn implementing(&self) -> Worker {
        let (task, unit) = self.w.implementing();
        let session = format!("s-{task}");
        self.state(&session, SessionState::Working);
        Worker {
            task,
            unit,
            session,
        }
    }

    /// A worker that is about to record its plan.
    fn planning(&self) -> Worker {
        let (task, unit) = self.w.starting();
        self.w.link(&task, &unit);
        let session = format!("s-{task}");
        Worker {
            task,
            unit,
            session,
        }
    }

    /// A worker that recorded its plan while IMPLEMENT was full, and is in no turn.
    fn waiting(&self) -> Worker {
        let worker = self.planning();
        self.keep(
            record_plan(&self.w.env(), &worker.unit, "first this")
                .unwrap()
                .1,
        );
        assert!(self.is_in(&worker, Phase::Plan), "IMPLEMENT is full");
        worker
    }

    /// IMPLEMENT is full, and one worker waits for it.
    fn line(&self) -> (Worker, Worker) {
        (self.implementing(), self.waiting())
    }

    fn is_in(&self, worker: &Worker, phase: Phase) -> bool {
        let task = self.w.queue.get(&worker.task).unwrap().unwrap();
        task.place_in(phase)
    }

    fn keep(&self, pointers: Vec<Pointer>) {
        self.w.outbox.park(self.w.now, pointers);
    }

    fn call(&self, tool: &str, worker: &Worker) {
        self.keep(self.w.told(tool, json!({"task": worker.task})).1);
    }

    /// The task of `worker` ends with its unit.
    fn ends(&self, worker: &Worker) {
        let units = self.w.units.units().unwrap();
        let mut units = units.into_iter().map(|u| u.record.id);
        let unit = units.find(|id| id.as_str() == worker.unit).unwrap();
        self.w.units.set_state(&unit, UnitState::Done).unwrap();
        self.keep(advance(&self.w.env(), &Projects::default()).unwrap());
    }

    /// The first task ends, and `next` has its place.
    fn frees(&self, first: &Worker, next: &Worker) {
        self.ends(first);
        assert!(self.is_in(next, Phase::Implement), "it got the place");
    }

    fn state(&self, session: &str, state: SessionState) {
        self.w.fake.state(session, state);
    }

    fn edit(&self, session: &str, f: impl FnOnce(&mut Session)) {
        let mut snapshot = self.w.fake.snapshot.lock().unwrap();
        f(snapshot
            .sessions
            .iter_mut()
            .find(|s| s.id == session)
            .unwrap());
    }

    fn reachable(&self, session: &str, reachable: bool) {
        self.edit(session, |s| s.reachable = reachable);
    }

    /// A message that `worker` was reminded of and did not read: its line is outstanding.
    fn earlier(&self, worker: &Worker) -> Option<Pointer> {
        store_worker_event(
            &self.w.message_env(),
            C,
            &worker.session,
            Some(&worker.unit),
            "k1",
            "note",
            "s",
            "{}",
        )
        .unwrap()
        .1
    }

    fn go_on_events(&self, worker: &Worker) -> Vec<String> {
        let all = self.w.messages.list(C).unwrap();
        all.into_iter()
            .map(|(m, _)| m)
            .filter(|m| m.message.event_type.as_deref() == Some("phase_open"))
            .filter(|m| m.message.to_session.as_ref() == Some(&worker.session))
            .map(|m| m.id)
            .collect()
    }

    fn patch(&self, worker: &Worker, patch: &StatePatch) {
        for id in self.go_on_events(worker) {
            self.w.messages.patch(&id, patch).unwrap();
        }
    }

    fn reads(&self, worker: &Worker) {
        let patch = StatePatch {
            acked_at: Some(self.w.now),
            ..StatePatch::default()
        };
        self.patch(worker, &patch);
    }

    /// The event of `worker` is stored, and no line was made for it.
    fn no_line(&self, worker: &Worker) {
        let patch = StatePatch {
            pointer_pending: Some(false),
            ..StatePatch::default()
        };
        self.patch(worker, &patch);
    }

    /// The orchestrator starts again: what it kept in memory is gone.
    fn restart(&mut self) {
        self.w.outbox = Outbox::default();
        self.go_ons = GoOns::default();
        boot(&self.w.env()).unwrap();
    }

    /// One second of `retry_parked`: the look, and what the outbox types then; the sessions typed into.
    fn second(&mut self) -> Vec<String> {
        let snapshot = || self.w.fake.snapshot.lock().unwrap().clone();
        look(&self.w.env(), &self.go_ons, &snapshot);
        let units = self.w.units.units().unwrap();
        let seen = snapshot();
        let deaf = *self.w.fake.deaf.lock().unwrap();
        let mut typed = Vec::new();
        for (since, pointer) in self.w.outbox.take_parked(&self.w.messages, self.w.now) {
            let Some(session) = pointer.session.clone() else {
                continue;
            };
            if units
                .iter()
                .any(|u| u.is_parked() && u.session_id.as_ref() == Some(&session))
            {
                continue;
            }
            let there = |s: &Session| s.id == session && s.reachable;
            if deaf || !seen.sessions.iter().any(there) {
                self.w.outbox.park(since, [pointer]);
            } else {
                assert!(pointer.text.contains("read_inbox"), "{pointer:?}");
                typed.push(session);
            }
        }
        self.w.now += 1;
        typed
    }

    fn seconds(&mut self, n: i64) -> Vec<String> {
        (0..n).flat_map(|_| self.second()).collect()
    }

    /// Lets the board look at its workers' sessions until nothing changes; what it typed.
    fn board_looks(&self) -> Vec<String> {
        for _ in 0..5 {
            self.w.look();
        }
        let calls = self.w.fake.called();
        calls
            .into_iter()
            .filter(|c| c.starts_with("prompt"))
            .collect()
    }

    /// `worker` waits for its place with its session stopped.
    fn parks(&self, worker: &Worker) {
        assert!(self.board_looks().is_empty());
        assert!(self.w.unit(&worker.unit).is_parked());
    }
}

const NONE: [String; 0] = [];

#[test]
fn a_session_that_was_away_for_long_is_told_once_it_is_back() {
    each(|mut r| {
        let (first, next) = r.line();
        r.reachable(&next.session, false);
        r.frees(&first, &next);
        assert_eq!(r.seconds(1_300), NONE);
        r.reachable(&next.session, true);
        assert_eq!(r.seconds(3), [next.session.as_str()]);
    });
}

#[test]
fn an_earlier_message_keeps_no_go_on_line_back() {
    each(|mut r| {
        // The place frees in the second in which the plan was recorded.
        let (first, next) = r.line();
        assert!(r.earlier(&next).is_some(), "its line was typed");
        r.state(&next.session, SessionState::Working);
        r.frees(&first, &next);
        assert_eq!(r.seconds(3), [next.session.as_str()]);
        assert_eq!(r.seconds(100), NONE, "it is in a turn");
    });
}

#[test]
fn a_parked_worker_that_rests_after_its_resume_is_told_once_more() {
    each(|mut r| {
        let (first, next) = r.line();
        r.parks(&next);
        r.frees(&first, &next);
        assert_eq!(r.seconds(5), NONE, "typing would start its session");
        assert_eq!(r.board_looks().len(), 1, "it is resumed");
        assert_eq!(r.seconds(29), NONE);
        assert_eq!(r.seconds(31), [next.session.as_str()]);
        assert_eq!(r.seconds(700), NONE);
    });
}

#[test]
fn a_parked_worker_with_an_earlier_line_is_told_at_its_resume_and_once_more() {
    each(|mut r| {
        let (first, next) = r.line();
        r.earlier(&next).unwrap();
        r.parks(&next);
        r.frees(&first, &next);
        assert_eq!(r.seconds(5), NONE);
        assert_eq!(r.board_looks().len(), 1);
        assert_eq!(r.seconds(60), [next.session.as_str()]);
        assert_eq!(r.seconds(700), NONE);
    });
}

#[test]
fn a_restart_before_the_line_is_made_good() {
    each(|mut r| {
        let (first, next) = r.line();
        r.frees(&first, &next);
        r.restart();
        assert_eq!(r.seconds(3), [next.session.as_str()]);

        // Also when the crash was between the event and its line.
        r.no_line(&next);
        r.w.outbox = Outbox::default();
        r.go_ons = GoOns::default();
        assert_eq!(r.second(), NONE, "its line may be made just now");
        assert_eq!(r.second(), [next.session.as_str()]);
        assert_eq!(r.go_on_events(&next).len(), 1);
    });
}

#[test]
fn a_restart_after_the_line_tells_a_worker_that_did_not_read() {
    each(|mut r| {
        let (first, next) = r.line();
        r.frees(&first, &next);
        assert_eq!(r.seconds(3), [next.session.as_str()]);
        r.restart();
        assert_eq!(r.seconds(3), [next.session.as_str()]);
        r.reads(&next);
        r.restart();
        assert_eq!(r.seconds(100), NONE);
        assert_eq!(r.go_on_events(&next).len(), 1, "one event for a move");
    });
}

#[test]
fn a_session_that_restarted_after_its_line_is_told_again() {
    each(|mut r| {
        let (first, next) = r.line();
        r.frees(&first, &next);
        assert_eq!(r.seconds(1), [next.session.as_str()]);
        r.state(&next.session, SessionState::Stopped);
        assert_eq!(r.seconds(50), NONE);
        r.state(&next.session, SessionState::Idle);
        assert_eq!(r.seconds(30), NONE);
        assert_eq!(r.seconds(30), [next.session.as_str()]);
    });
}

#[test]
fn no_third_line_is_sent_over_a_line_that_was_given_up() {
    each(|mut r| {
        let (first, next) = r.line();
        r.frees(&first, &next);
        assert_eq!(r.seconds(1), [next.session.as_str()]);
        // Its second line cannot be typed for longer than the outbox keeps one.
        *r.w.fake.deaf.lock().unwrap() = true;
        assert_eq!(r.seconds(1_300), NONE);
        *r.w.fake.deaf.lock().unwrap() = false;
        assert_eq!(r.seconds(3), [next.session.as_str()]);
        assert_eq!(r.seconds(1_300), NONE);
    });
}

#[test]
fn a_line_that_waits_for_the_session_is_shared() {
    each(|mut r| {
        let (first, next) = r.line();
        r.reachable(&next.session, false);
        r.keep(r.earlier(&next).into_iter().collect());
        r.frees(&first, &next);
        assert_eq!(r.seconds(5), NONE);
        r.reachable(&next.session, true);
        r.state(&next.session, SessionState::Working);
        assert_eq!(r.seconds(100), [next.session.as_str()], "one for both");
    });
}

#[test]
fn only_a_worker_that_rests_for_a_while_is_told_again() {
    each(|mut r| {
        let (first, next) = r.line();
        r.frees(&first, &next);
        assert_eq!(r.seconds(1), [next.session.as_str()]);
        let s = next.session.as_str();
        r.state(s, SessionState::Working);
        assert_eq!(r.seconds(100), NONE, "in a turn");
        let idle = |r: &mut Rig| {
            r.state(s, SessionState::Idle);
            r.edit(s, |row| row.paused_on_user = false);
            r.reachable(s, true);
            assert_eq!(r.seconds(29), NONE);
        };
        idle(&mut r);
        r.state(s, SessionState::Working);
        assert_eq!(r.second(), NONE);
        idle(&mut r);
        r.edit(s, |row| row.paused_on_user = true);
        assert_eq!(r.seconds(100), NONE, "at a prompt");
        idle(&mut r);
        r.state(s, SessionState::Stopped);
        assert_eq!(r.seconds(100), NONE, "down");
        idle(&mut r);
        r.reachable(s, false);
        assert_eq!(r.seconds(100), NONE, "unknown");
        idle(&mut r);
        assert_eq!(r.seconds(2), [next.session.as_str()]);
    });
}

#[test]
fn a_worker_that_read_its_event_is_told_nothing() {
    each(|mut r| {
        let (first, next) = r.line();
        r.frees(&first, &next);
        r.reads(&next);
        assert_eq!(r.seconds(100), NONE);
    });
    // The one more line is for its go-on event, not for a later message that it was reminded of.
    each(|mut r| {
        let (first, next) = r.line();
        r.frees(&first, &next);
        assert_eq!(r.seconds(1), [next.session.as_str()]);
        r.reads(&next);
        assert!(r.earlier(&next).is_some(), "its line was typed");
        assert_eq!(r.seconds(100), NONE);
    });
}

#[test]
fn a_task_that_implements_no_more_is_told_nothing() {
    let leaves: [fn(&Rig, &Worker); 4] = [
        |r, next| drop(r.w.report_told(&next.unit)),
        |r, next| r.call("hold_task", next),
        |r, next| {
            r.call("hold_task", next);
            r.call("resume_task", next);
        },
        |r, next| r.ends(next),
    ];
    for leave in leaves {
        each(|mut r| {
            let (first, next) = r.line();
            r.frees(&first, &next);
            assert_eq!(r.seconds(1), [next.session.as_str()]);
            leave(&r, &next);
            // What they tell of themselves is not the go-on line.
            r.w.outbox = Outbox::default();
            assert_eq!(r.seconds(100), NONE);
        });
    }
}

#[test]
fn a_task_that_moves_with_its_plan_gets_todays_line_only() {
    each(|mut r| {
        let worker = r.planning();
        r.keep(record_plan(&r.w.env(), &worker.unit, "p").unwrap().1);
        assert!(r.is_in(&worker, Phase::Implement));
        assert_eq!(r.seconds(200), [worker.session.as_str()]);
        r.no_line(&worker);
        assert_eq!(r.seconds(200), NONE);
    });
}

#[test]
fn several_places_wake_several_workers() {
    each(|mut r| {
        let (_first, a) = r.line();
        let b = r.waiting();
        // A raised limit frees places too.
        r.places(3);
        r.keep(advance(&r.w.env(), &Projects::default()).unwrap());
        assert!(r.is_in(&a, Phase::Implement) && r.is_in(&b, Phase::Implement));
        let mut typed = r.seconds(3);
        typed.sort();
        let mut both = vec![a.session.clone(), b.session.clone()];
        both.sort();
        assert_eq!(typed, both);
        for next in [&a, &b] {
            assert_eq!(r.go_on_events(next).len(), 1);
        }
    });
}

#[test]
fn a_place_that_a_held_or_reported_task_leaves_wakes_the_next() {
    let leaves: [fn(&Rig, &Worker); 2] = [
        |r, first| r.call("hold_task", first),
        |r, first| r.keep(r.w.report_told(&first.unit).1),
    ];
    for leave in leaves {
        each(|mut r| {
            let (first, next) = r.line();
            leave(&r, &first);
            assert!(r.is_in(&next, Phase::Implement));
            let typed = r.seconds(3);
            let to_next = typed.iter().filter(|s| **s == next.session).count();
            assert_eq!(to_next, 1, "{typed:?}");
        });
    }
}

#[test]
fn a_worker_in_the_turn_of_its_plan_is_told_again_once_it_rests() {
    each(|mut r| {
        let (first, next) = r.line();
        r.state(&next.session, SessionState::Working);
        r.frees(&first, &next);
        assert_eq!(r.seconds(60), [next.session.as_str()]);
        r.state(&next.session, SessionState::Idle);
        assert_eq!(r.seconds(60), [next.session.as_str()]);
        assert_eq!(r.seconds(700), NONE);
    });
}
