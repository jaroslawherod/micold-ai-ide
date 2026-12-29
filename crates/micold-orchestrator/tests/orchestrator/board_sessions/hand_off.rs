//! The look at the worker of a hand-off (#3060 T071, FR-028 to FR-032), over a directory that is played: how
//! its session comes back, what it is told, and how a hand-off ends that no report ends.

use micold_core::coordination::hand_off::{HandOff, HandOffOutcome, HandOffState, TRY_SECS};
use micold_core::fleet::store::StoreError;
use micold_core::platform::protocol::messages::CoordinatorCallError;
use micold_orchestrator::coordination::hand_offs::{self, HandOffLooks, MAX_REPORT_BYTES};
use micold_orchestrator::coordination::hand_offs_store::SqlHandOffsStore;
use micold_orchestrator::coordination::operations::report_hand_off;
use HandOffState::{Due, Ended, GivenUp, Running};

use super::*;

struct Hand {
    w: World,
    store: SqlHandOffsStore,
    looks: HandOffLooks,
    /// The task whose flow the store does not read.
    broken: Option<String>,
}

fn each_hand(case: impl Fn(Hand)) {
    each(|w| {
        case(Hand {
            store: SqlHandOffsStore::new(w.db.clone(), TenantId::default()),
            looks: HandOffLooks::default(),
            broken: None,
            w: World {
                hands_off: true,
                ..w
            },
        })
    });
}

impl Hand {
    /// A task that is Done since its pull request was merged on GitHub: its id, unit and session.
    fn merged(&self) -> (String, String, String) {
        let (task, unit, session, monitor) = self.w.parked();
        self.w.now_read_as_merged(&monitor);
        (task, unit, session)
    }

    fn of(&self, task: &str) -> HandOff {
        self.store.get(task).unwrap().expect("a hand-off")
    }

    fn at(&self, task: &str) -> (HandOffState, u32) {
        let hand_off = self.of(task);
        (hand_off.state, hand_off.tries)
    }

    /// Both looks of the board, once; what they called.
    fn look(&self) -> Vec<String> {
        self.w.look();
        let w = &self.w;
        let env = SessionsEnv {
            queue: w.env(),
            directory: &w.fake,
            handle: w.runtime.handle(),
            looks: &w.looks,
            room: &|_| w.room,
            flow_of: &|task| match self.broken.as_deref() == Some(task) {
                true => Err(StoreError::Corrupt {
                    path: "flow".into(),
                    reason: "torn".to_owned(),
                }),
                false => Ok(w.flow.clone()),
            },
            worker_model: &|_| SessionPicks::stored(Some("haiku".to_owned()), None).model,
            came_up: &|unit| w.up.lock().unwrap().push(unit.to_owned()),
        };
        hand_offs::look(&env, &self.store, &self.looks).unwrap();
        w.fake.called()
    }

    /// Looks, a second between them, until one calls something: that.
    fn acts(&mut self) -> Vec<String> {
        for _ in 0..5 {
            self.w.now += 1;
            let called = self.look();
            if !called.is_empty() {
                return called;
            }
        }
        Vec::new()
    }

    /// The prompt that is typed next, to `session`.
    fn prompt(&mut self, session: &str) -> String {
        let called = self.acts();
        let [one] = &called[..] else {
            panic!("one prompt: {called:?}")
        };
        let text = one.strip_prefix(&format!("prompt {session}: "));
        text.unwrap_or_else(|| panic!("{one}")).to_owned()
    }

    /// What is called while time enough goes by for the look at the workers that are over.
    fn at_the_end(&mut self) -> Vec<String> {
        let looks = (0..4).flat_map(|_| self.acts());
        looks.collect()
    }

    /// Whether `session` stands at a prompt of the CLI that only the user answers.
    fn asks_the_user(&self, session: &str, asks: bool) {
        let mut snapshot = self.w.fake.snapshot.lock().unwrap();
        let mut sessions = snapshot.sessions.iter_mut();
        let row = sessions.find(|s| s.id == session).unwrap();
        row.paused_on_user = asks;
        row.state = match asks {
            true => SessionState::Waiting,
            false => SessionState::Idle,
        };
    }

    fn reports(&self, unit: &str, body: &str) -> Result<Value, CoordinatorCallError> {
        let unit = self.w.unit(unit);
        report_hand_off::run(&self.w.env(), &self.store, &unit, "finished", body)
    }
}

impl World {
    /// The worker `unit` of `task` reports `outcome` without a pull request.
    fn says_done(&self, task: &str, unit: &str, outcome: &str) {
        let caller = Caller::Worker {
            unit: Box::new(self.unit(unit)),
            session: format!("s-{task}"),
        };
        let done = json!({"outcome": outcome, "body": "nothing to change"});
        serve_message(&self.env(), &caller, "report_done", &done.to_string()).unwrap();
        advance(&self.env(), &Projects::default()).unwrap();
    }

    fn now_read_as_merged(&self, monitor: &str) {
        self.read_as(monitor, PrState::Merged, "h1", Ci::Passing);
    }
}

/// FR-028, US6.1: the worker that was parked for the checks is resumed, and told once. Its session is not
/// stopped before it reported.
#[test]
fn a_parked_worker_is_resumed_for_its_hand_off_and_told_once() {
    each_hand(|mut h| {
        let (task, unit, session) = h.merged();
        assert_eq!(h.at(&task), (Due, 0));
        assert_eq!(h.acts(), [format!("restart {session}")]);
        let text = h.prompt(&session);
        for part in ["$MICOLD_FLOW_PROGRAM\" at done", "report_hand_off("] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(!text.contains("do the thing"), "it knows its task: {text}");
        assert_eq!(h.at(&task), (Running, 1));
        assert!(!h.w.unit(&unit).is_parked());
        assert_eq!(h.w.up.lock().unwrap().last(), Some(&unit));
        h.w.fake.state(&session, SessionState::Working);
        h.w.now += TRY_SECS / 2;
        assert!(h.acts().is_empty(), "its turn runs");

        let answer = h.reports(&unit, " each line holds ").unwrap();
        assert_eq!(
            (&answer["task"], &answer["hand_off"]),
            (&json!(task), &json!("ended"))
        );
        let ended = h.of(&task);
        assert_eq!(
            (ended.state, ended.outcome),
            (Ended, Some(HandOffOutcome::Finished))
        );
        assert_eq!(ended.note.as_deref(), Some("each line holds"));
        // The answer was lost, and the worker says it again; another report is none.
        assert_eq!(h.reports(&unit, "each line holds").unwrap(), answer);
        assert_eq!(h.reports(&unit, "or not").unwrap_err().code, "no_hand_off");
        // Its unit is closed like that of any task that is over.
        h.w.fake.state(&session, SessionState::Idle);
        assert_eq!(h.acts(), [format!("stop {session}")]);
    });
}

/// FR-032: a task without a pull request has one too, and its worker, which is in its last turn, is asked
/// once that is over.
#[test]
fn a_worker_without_a_pull_request_is_asked_after_its_turn() {
    each_hand(|mut h| {
        let (task, unit) = h.w.implementing();
        let session = format!("s-{task}");
        h.w.fake.state(&session, SessionState::Working);
        let early = h.reports(&unit, "done").unwrap_err();
        assert_eq!(early.code, "no_hand_off");
        h.w.says_done(&task, &unit, "succeeded");
        assert_eq!(h.w.queue.get(&task).unwrap().unwrap().phase_text(), "done");
        assert_eq!(h.at(&task), (Due, 0));
        assert!(h.acts().is_empty(), "its turn runs");
        assert_eq!(h.reports(&unit, "done").unwrap_err().code, "no_hand_off");
        h.w.fake.state(&session, SessionState::Idle);
        h.prompt(&session);
        assert_eq!(h.at(&task), (Running, 1));
    });
}

/// FR-031: a session that does not come up is tried once, then a new one is made in the workspace, by the
/// flow of the task. When that is not there in time either, the hand-off is given up.
#[test]
fn a_worker_that_does_not_come_up_is_replaced_once_and_then_given_up() {
    each_hand(|mut h| {
        let (task, unit, session) = h.merged();
        h.w.flow = Some(flow_of(&task));
        *h.w.fake.dead.lock().unwrap() = true;
        assert_eq!(h.acts(), [format!("restart {session}")]);
        assert!(h.acts().is_empty(), "it may take a minute");
        h.w.now += 60;
        let made = h.acts();
        assert_eq!(h.at(&task), (Due, 1));
        let location = format!("create d1:a d1:{} by d1ge57", task_branch(&task));
        assert_eq!(made, ["flow d1ge57".to_owned(), location]);
        let new = h.w.unit(&unit).session_id.unwrap();
        assert_ne!(new, session);
        h.w.fake.state(&new, SessionState::Stopped);
        h.w.now += 60;
        assert!(h.acts().is_empty());
        let over = h.of(&task);
        assert_eq!((over.state, over.tries), (GivenUp, 2));
        assert!(over.note.unwrap().contains("did not start"));
        // It comes up after all, when nobody waits for it any more.
        assert!(h.acts().is_empty());
        h.w.now += 60;
        h.w.fake.state(&new, SessionState::Idle);
        assert_eq!(h.at_the_end(), [format!("stop {new}")]);
    });
}

/// FR-030: a session that starts while its hand-off ends is stopped once it is there: one whose coordinator
/// closed it, and one that answers the first prompt when it was brought back for a second. One that somebody
/// starts much later runs on.
#[test]
fn a_session_that_comes_up_after_the_end_of_its_hand_off_is_stopped() {
    for late in [false, true] {
        each_hand(|mut h| {
            let (task, unit, session) = h.merged();
            *h.w.fake.dead.lock().unwrap() = true;
            assert_eq!(h.acts(), [format!("restart {session}")]);
            let id = h.w.unit(&unit).record.id;
            h.w.units.set_state(&id, UnitState::Done).unwrap();
            assert!(h.acts().is_empty());
            assert_eq!(h.at(&task), (GivenUp, 0));
            let stopped = match late {
                true => vec![],
                false => vec![format!("stop {session}")],
            };
            if late {
                h.w.now += 300;
                assert!(h.at_the_end().is_empty());
            }
            h.w.fake.state(&session, SessionState::Idle);
            assert_eq!(h.at_the_end(), stopped);
        });
    }
    each_hand(|mut h| {
        let (task, unit, session) = h.merged();
        h.acts();
        h.prompt(&session);
        h.w.fake.state(&session, SessionState::Stopped);
        *h.w.fake.dead.lock().unwrap() = true;
        assert_eq!(h.acts(), [format!("restart {session}")]);
        h.w.fake.state(&session, SessionState::Working);
        h.reports(&unit, "each line holds").unwrap();
        assert_eq!(h.at(&task), (Ended, 1));
        assert!(h.at_the_end().is_empty(), "its turn runs");
        h.w.fake.state(&session, SessionState::Idle);
        assert_eq!(h.at_the_end(), [format!("stop {session}")]);
    });
}

/// FR-028: the second try goes on in the same conversation where the session came up before.
#[test]
fn a_session_that_ends_in_its_turn_is_resumed_and_not_replaced() {
    each_hand(|mut h| {
        let (task, _, session) = h.merged();
        h.acts();
        h.prompt(&session);
        h.w.fake.state(&session, SessionState::Stopped);
        assert_eq!(h.acts(), [format!("restart {session}")]);
        assert_eq!(h.of(&task).note.as_deref(), Some("its session ended"));
        assert!(h.prompt(&session).contains("asked before"));
        assert_eq!(h.at(&task), (Running, 2));
    });
}

/// FR-028: a session that its daemon does not know any more cannot go on, so the last try is not spent on it.
#[test]
fn a_session_that_its_daemon_forgot_in_its_turn_is_replaced() {
    each_hand(|mut h| {
        let (task, _, session) = h.merged();
        h.acts();
        h.prompt(&session);
        let mut snapshot = h.w.fake.snapshot.lock().unwrap();
        snapshot.sessions.retain(|s| s.id != session);
        drop(snapshot);
        let made = h.acts();
        assert!(made[0].starts_with("create "), "{made:?}");
        assert!(h.prompt("s-new").contains("earlier session"));
        assert_eq!(h.at(&task), (Running, 2));
    });
}

/// A session that stands at a permission prompt or a question for the user is in its turn: nothing is typed
/// there, which would answer it, and its hand-off goes on.
#[test]
fn nothing_is_typed_into_a_session_that_asks_the_user() {
    each_hand(|mut h| {
        let (task, _, session) = h.merged();
        h.acts();
        h.asks_the_user(&session, true);
        assert!(h.acts().is_empty(), "before the prompt");
        assert_eq!(h.at(&task), (Due, 0));
        h.asks_the_user(&session, false);
        h.prompt(&session);
        h.asks_the_user(&session, true);
        h.w.now += 300;
        assert!(h.acts().is_empty(), "in the turn of the hand-off");
        assert_eq!(h.at(&task), (Running, 1));
        h.asks_the_user(&session, false);
        h.prompt(&session);
        assert_eq!(h.at(&task), (Running, 2));
    });
}

/// A hand-off that cannot go on holds up no other, and is over in its time.
#[test]
fn a_hand_off_that_fails_leaves_the_others_alone() {
    each_hand(|mut h| {
        let (one, _, resumed) = h.merged();
        let (two, unit) = h.w.implementing();
        let live = format!("s-{two}");
        h.w.says_done(&two, &unit, "succeeded");
        // They are looked at in the order of their ids.
        let mut both = [(one, resumed), (two, live)];
        both.sort();
        let [(first, _), (second, session)] = both;
        h.broken = Some(first.clone());
        let called = h.at_the_end();
        let asked = |text: &&String| text.starts_with("prompt ");
        let asked: Vec<&String> = called.iter().filter(asked).collect();
        assert_eq!(asked.len(), 1, "{called:?}");
        assert!(asked[0].starts_with(&format!("prompt {session}: ")));
        assert_eq!((h.at(&first), h.at(&second)), ((Due, 0), (Running, 1)));
        h.w.fake.state(&session, SessionState::Working);
        for _ in 0..2 {
            h.w.now += TRY_SECS;
            h.look();
        }
        assert_eq!(h.at(&first), (GivenUp, 2));
    });
}

/// A worker that failed cannot run beside another one in its worktree: it waits for that one, and no longer than
/// a hand-off may take.
#[test]
fn a_worker_whose_worktree_another_one_has_is_given_up_in_time() {
    each_hand(|mut h| {
        let (task, unit, _) = h.merged();
        let id = h.w.unit(&unit).record.id;
        h.w.units.set_state(&id, UnitState::Failed).unwrap();
        let other = NewUnit::new("a", task_branch(&task), "d1").unwrap();
        h.w.units.start_unit(other).unwrap();
        assert!(h.acts().is_empty());
        assert_eq!(h.at(&task), (Due, 0));
        for tries in 1..=2 {
            h.w.now += TRY_SECS;
            h.look();
            assert_eq!(h.at(&task).1, tries);
        }
        assert_eq!(h.at(&task).0, GivenUp);
    });
}

/// FR-029: a report has a limit, as the event that carries it has more to say. One that is refused ends nothing.
#[test]
fn a_report_that_is_too_long_is_refused() {
    each_hand(|mut h| {
        let (task, unit, session) = h.merged();
        h.acts();
        h.prompt(&session);
        let over = h.reports(&unit, &"x".repeat(MAX_REPORT_BYTES + 1));
        assert_eq!(over.unwrap_err().code, "too_large");
        assert_eq!(h.at(&task), (Running, 1));
        h.reports(&unit, &"x".repeat(MAX_REPORT_BYTES)).unwrap();
        assert_eq!(h.at(&task), (Ended, 1));
    });
}

/// FR-028: a session that replaces the worker's knows nothing of the task, so its prompt says it.
#[test]
fn a_new_session_reads_the_task_with_its_prompt() {
    each_hand(|mut h| {
        let (task, _, _) = h.merged();
        h.w.flow = Some(flow_of(&task));
        *h.w.fake.dead.lock().unwrap() = true;
        h.acts();
        h.w.now += 60;
        h.acts();
        let text = h.prompt("s-new");
        assert!(text.starts_with("do the thing"), "{text}");
        for part in [
            "first this",
            "Its pull requests: ",
            "earlier session",
            "report_hand_off(",
        ] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert_eq!(h.at(&task), (Running, 2));
    });
}

/// FR-031, US6.4: a turn that ends without a report is one of the two tries, and so is one that takes too
/// long.
#[test]
fn a_turn_without_a_report_is_asked_for_once_more() {
    each_hand(|mut h| {
        let (task, _, session) = h.merged();
        h.acts();
        h.prompt(&session);
        // A session may take a moment to begin its turn.
        assert!(h.acts().is_empty());
        assert_eq!(h.at(&task), (Running, 1));
        h.w.now += 30;
        let again = h.prompt(&session);
        assert!(again.contains("asked before"), "{again}");
        assert_eq!(h.at(&task), (Running, 2));
        h.w.fake.state(&session, SessionState::Working);
        h.w.now += TRY_SECS;
        assert!(h.acts().is_empty());
        let over = h.of(&task);
        assert_eq!(over.state, GivenUp);
        assert!(over.note.unwrap().contains("30 minutes"));
    });
}

/// A worker that asked its coordinator ends its turn to wait for the answer: that is no failed try.
#[test]
fn a_question_to_the_coordinator_keeps_the_hand_off_open() {
    each_hand(|mut h| {
        let (task, unit, session) = h.merged();
        h.acts();
        h.prompt(&session);
        h.w.question(&unit, &session);
        h.w.now += 300;
        assert!(h.acts().is_empty());
        assert_eq!(h.at(&task), (Running, 1));
        h.w.now += TRY_SECS;
        h.acts();
        assert_eq!(h.at(&task).1, 2, "but its time is over");
    });
}

/// FR-030: a worker waits for room on its machine as long as it takes, like any that is resumed.
#[test]
fn a_hand_off_waits_for_room_without_a_try() {
    each_hand(|mut h| {
        h.w.room = false;
        let (task, _, session) = h.merged();
        for _ in 0..4 {
            assert!(h.acts().is_empty());
            h.w.now += TRY_SECS;
        }
        assert_eq!(h.at(&task), (Due, 0));
        assert!(
            h.w.waiting(&task).is_null(),
            "the card of a task that is Done waits for nothing"
        );
        h.w.room = true;
        assert_eq!(h.acts(), [format!("restart {session}")]);
    });
}

/// A prompt that did not reach the session is typed again by the next look.
#[test]
fn a_prompt_that_was_not_taken_is_typed_again() {
    each_hand(|mut h| {
        let (task, _, session) = h.merged();
        h.acts();
        *h.w.fake.deaf.lock().unwrap() = true;
        assert_eq!(h.acts(), [format!("unheard {session}")]);
        assert_eq!(h.at(&task), (Due, 0));
        *h.w.fake.deaf.lock().unwrap() = false;
        h.prompt(&session);
        assert_eq!(h.at(&task), (Running, 1));
    });
}

/// A worker that failed before somebody merged its work, one whose coordinator closed it, and one whose
/// workspace is gone.
#[test]
fn a_worker_that_failed_is_brought_back_and_one_that_is_gone_is_given_up() {
    each_hand(|mut h| {
        let (task, unit, session) = h.merged();
        let id = h.w.unit(&unit).record.id;
        h.w.units.set_state(&id, UnitState::Failed).unwrap();
        assert_eq!(h.acts(), [format!("restart {session}")]);
        assert_eq!(h.w.unit(&unit).record.state, UnitState::Running);
        h.prompt(&session);
        h.w.units.set_state(&id, UnitState::Done).unwrap();
        h.look();
        assert_eq!(h.at(&task), (GivenUp, 1));
        assert!(h.of(&task).note.unwrap().contains("closed"));
    });
    each_hand(|mut h| {
        let (task, _, _) = h.merged();
        h.w.fake.snapshot.lock().unwrap().locations[0].status = LocationStatus::Missing;
        h.look();
        assert_eq!(h.at(&task), (Due, 0), "one look may be wrong");
        h.w.now += 1;
        h.look();
        assert_eq!(h.at(&task), (GivenUp, 0));
    });
}

/// FR-032, US6.5: a task that was rejected or failed has none, and neither has one that started before
/// there were flows.
#[test]
fn a_task_that_did_not_get_done_or_has_no_flow_has_no_hand_off() {
    for kind in [DecisionKind::RejectClose, DecisionKind::RejectTodo] {
        each_hand(|h| {
            h.w.decided(kind);
            assert!(h.store.open().unwrap().is_empty(), "{kind:?}");
        });
    }
    each_hand(|h| {
        let (task, unit) = h.w.implementing();
        h.w.says_done(&task, &unit, "failed");
        assert_eq!(h.store.get(&task).unwrap(), None);
    });
    each_hand(|h| {
        let (task, _, _, monitor) = h.w.parked();
        h.w.forget_flows();
        h.w.now_read_as_merged(&monitor);
        assert_eq!(h.w.queue.get(&task).unwrap().unwrap().phase_text(), "done");
        assert_eq!(h.store.get(&task).unwrap(), None);
    });
}
