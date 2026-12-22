//! Parking, resuming and replacing the sessions of the board's workers (#2814 M2, T030), over the
//! SQL stores of both dialects and a directory that keeps its sessions in memory.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use futures_util::FutureExt;
use micold_core::client_api::messages::{
    ContentEntry, Daemon, DaemonStatus, Location, LocationStatus, NewSessionKind, Project, Session,
    SessionState, Snapshot,
};
use micold_core::orchestrator::board::{BlockCause, WaitCause};
use micold_core::orchestrator::message::{
    AnsweredBy, MessageKind, MessageStore, NewMessage, StatePatch,
};
use micold_core::orchestrator::pr_monitor::{Ci, PrDetails, PrRead, PrState, Review};
use micold_core::orchestrator::{
    CoordinatorId, NewUnit, StoredUnit, TenantId, UnitId, UnitState, UnitStore,
};
use micold_core::protocol::messages::{ActivitySignal, WireLifecycle};
use micold_core::session::SessionId;
use micold_daemon::orchestrator::board::{advance, record_plan, reported, wall_ms, Projects};
use micold_daemon::orchestrator::board_sessions::{run, Looks, SessionsEnv};
use micold_daemon::orchestrator::coordinator_calls::apply_room;
use micold_daemon::orchestrator::db::messages::SqlMessageStore;
use micold_daemon::orchestrator::db::pr_monitors::{Registered, SqlPrStore};
use micold_daemon::orchestrator::db::queue::SqlQueueStore;
use micold_daemon::orchestrator::db::reservations::SqlReservationStore;
use micold_daemon::orchestrator::db::units::SqlUnitStore;
use micold_daemon::orchestrator::db::StoreHandle;
use micold_daemon::orchestrator::directory::{ApiError, CreateOptions, LinkDirectory};
use micold_daemon::orchestrator::messages::{
    answer, gone_sessions, serve as serve_message, settle_exited, stopped_sessions, Caller,
    MessageEnv, Pointer,
};
use micold_daemon::orchestrator::outbox::Outbox;
use micold_daemon::orchestrator::pr_watch::{apply_read, PrEnv};
use micold_daemon::orchestrator::queue::{claim, serve, task_branch, QueueEnv};
use micold_daemon::orchestrator::unit_supervision::{UnitAction, UnitSupervisor};
use serde_json::{json, Value};

use super::store_support::dialect_handles;

/// The coordinator whose row starting a unit makes.
const C: &str = micold_core::orchestrator::IMPLICIT_COORDINATOR;

/// The directory of one daemon, `d1`, whose sessions stop and start at once unless told not to.
#[derive(Default)]
struct Fake {
    snapshot: Mutex<Snapshot>,
    calls: Mutex<Vec<String>>,
    /// A restart that does not bring the session back.
    dead: Mutex<bool>,
}

impl Fake {
    fn state(&self, session: &str, state: SessionState) {
        let mut snapshot = self.snapshot.lock().unwrap();
        let found = snapshot.sessions.iter_mut().find(|s| s.id == session);
        found.unwrap().state = state;
    }

    fn place(&self, session: &str, branch: &str) {
        let mut snapshot = self.snapshot.lock().unwrap();
        let location = format!("d1:{branch}");
        if !snapshot.locations.iter().any(|l| l.id == location) {
            snapshot.locations.push(Location {
                id: location.clone(),
                project_id: "d1:a".to_owned(),
                name: branch.to_owned(),
                branch: branch.to_owned(),
                is_default: false,
                status: LocationStatus::Clean,
                parent_id: None,
            });
        }
        snapshot.sessions.push(session_row(session, &location));
    }

    fn called(&self) -> Vec<String> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }

    fn call(&self, text: String) {
        self.calls.lock().unwrap().push(text);
    }
}

fn session_row(id: &str, location: &str) -> Session {
    serde_json::from_value(json!({
        "id": id, "location_id": location, "name": "claude", "kind": "structured",
        "state": "idle", "reachable": true,
    }))
    .unwrap()
}

impl LinkDirectory for Fake {
    fn list(&self) -> BoxFuture<'_, Snapshot> {
        let snapshot = self.snapshot.lock().unwrap().clone();
        async move { snapshot }.boxed()
    }
    fn read_session<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a str,
        _: bool,
    ) -> BoxFuture<'a, Result<Vec<ContentEntry>, ApiError>> {
        async { Ok(Vec::new()) }.boxed()
    }
    fn changed(&self) -> BoxFuture<'_, ()> {
        futures_util::future::pending().boxed()
    }
    fn stop_session<'a>(
        &'a self,
        _: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.call(format!("stop {session}"));
        self.state(session, SessionState::Stopped);
        async { Ok(()) }.boxed()
    }
    fn restart_session<'a>(
        &'a self,
        _: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.call(format!("restart {session}"));
        if !*self.dead.lock().unwrap() {
            self.state(session, SessionState::Idle);
        }
        async { Ok(()) }.boxed()
    }
    fn create_session<'a>(
        &'a self,
        _: &'a str,
        project: &'a str,
        location: &'a str,
        _: &'a NewSessionKind,
        options: CreateOptions<'a>,
    ) -> BoxFuture<'a, Result<String, ApiError>> {
        assert!(options.prompt.is_none(), "the prompt follows the store");
        self.call(format!("create {project} {location}"));
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.sessions.push(session_row("s-new", location));
        async { Ok("s-new".to_owned()) }.boxed()
    }
    fn send_prompt<'a>(
        &'a self,
        _: &'a str,
        session: &'a str,
        text: &'a str,
        _: Vec<micold_core::protocol::messages::ImageAttachment>,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.call(format!("prompt {session}: {text}"));
        async { Ok(()) }.boxed()
    }
}

struct World {
    db: Arc<StoreHandle>,
    queue: SqlQueueStore,
    messages: SqlMessageStore,
    prs: SqlPrStore,
    units: SqlUnitStore,
    outbox: Outbox,
    looks: Looks,
    fake: Fake,
    runtime: tokio::runtime::Runtime,
    room: bool,
    now: i64,
}

fn each(case: impl Fn(World)) {
    for (_, handle, _keep) in dialect_handles() {
        let tenant = TenantId::default;
        let fake = Fake::default();
        {
            let mut snapshot = fake.snapshot.lock().unwrap();
            snapshot.daemons.push(Daemon {
                id: "d1".to_owned(),
                name: "one".to_owned(),
                status: DaemonStatus::Online,
            });
            snapshot.projects.push(Project {
                id: "d1:a".to_owned(),
                daemon_id: "d1".to_owned(),
                name: "a".to_owned(),
                clone: None,
                identity: "a".to_owned(),
                coordinator: None,
            });
        }
        case(World {
            queue: SqlQueueStore::new(handle.clone(), tenant()),
            messages: SqlMessageStore::new(handle.clone(), tenant()),
            prs: SqlPrStore::new(handle.clone(), tenant()),
            units: SqlUnitStore::new(handle.clone(), tenant()),
            db: handle,
            outbox: Outbox::default(),
            looks: Looks::default(),
            fake,
            runtime: tokio::runtime::Runtime::new().unwrap(),
            room: true,
            now: 1_000,
        });
    }
}

impl World {
    fn env(&self) -> QueueEnv<'_> {
        QueueEnv {
            queue: &self.queue,
            messages: &self.messages,
            units: &self.units,
            outbox: &self.outbox,
            now: self.now,
        }
    }

    fn message_env(&self) -> MessageEnv<'_> {
        MessageEnv {
            messages: &self.messages,
            units: &self.units,
            now: self.now,
        }
    }

    fn call(&self, tool: &str, args: Value) -> Value {
        let (value, _) = serve(
            &self.env(),
            C,
            &["a".to_owned()],
            &|p| Some(p.to_owned()),
            &|_| vec!["repo".to_owned()],
            tool,
            &args.to_string(),
        )
        .unwrap();
        value
    }

    /// A task of project `a` whose worker implements, live in its workspace.
    fn implementing(&self) -> (String, String) {
        let made = self.call(
            "enqueue_task",
            json!({"project": "a", "title": "one", "brief": "do the thing"}),
        );
        let task = made["id"].as_str().unwrap().to_owned();
        claim(&self.env(), C, &["a".to_owned()], &task, false).unwrap();
        let session = format!("s-{task}");
        let new = NewUnit::new("a", task_branch(&task), "d1")
            .unwrap()
            .for_coordinator(CoordinatorId::new(C))
            .with_session(&session);
        let unit = self.units.start_unit(new).unwrap().record.id;
        self.queue.link_unit(&task, unit.as_str()).unwrap();
        self.fake.place(&session, &task_branch(&task));
        record_plan(&self.env(), unit.as_str(), "first this").unwrap();
        // It read that IMPLEMENT is open.
        for (m, _) in self.messages.list(C).unwrap() {
            let read = StatePatch {
                acked_at: Some(self.now),
                ..Default::default()
            };
            self.messages.patch(&m.id, &read).unwrap();
        }
        (task, unit.as_str().to_owned())
    }

    fn report(&self, unit: &str) -> String {
        let made = self
            .prs
            .register(C, "a", "repo", 12, Some(unit), self.now)
            .unwrap();
        let Registered::Monitor(m) = made else {
            panic!("watched elsewhere");
        };
        reported(&self.env(), unit, wall_ms() - 1).unwrap();
        m.id
    }

    fn read(&self, monitor: &str, head: &str, ci: Ci) {
        let m = self.prs.get(monitor).unwrap().unwrap();
        let read = PrRead::Read {
            state: PrState::Open,
            ci,
            failing_checks: vec![],
            review: Review::None,
            head: Some(head.to_owned()),
            url: None,
            details: Box::new(PrDetails {
                checks_key: "t1".to_owned(),
                ..PrDetails::default()
            }),
        };
        let env = PrEnv {
            prs: &self.prs,
            messages: &self.messages,
            units: &self.units,
            now: self.now,
        };
        apply_read(&env, &m, &read).unwrap();
        advance(&self.env(), &Projects::default()).unwrap();
    }

    fn look(&self) -> Vec<Pointer> {
        let env = SessionsEnv {
            queue: self.env(),
            directory: &self.fake,
            handle: self.runtime.handle(),
            looks: &self.looks,
            room: &|_| self.room,
        };
        run(&env).unwrap().0
    }

    fn unit(&self, unit: &str) -> StoredUnit {
        let units = self.units.units().unwrap();
        units
            .into_iter()
            .find(|u| u.record.id.as_str() == unit)
            .unwrap()
    }

    /// An item in CI whose worker is parked: the unit, its session, the monitor.
    fn parked(&self) -> (String, String, String, String) {
        let (task, unit) = self.implementing();
        let monitor = self.report(&unit);
        self.look();
        self.look();
        assert_eq!(self.fake.called(), [format!("stop s-{task}")]);
        assert!(self.unit(&unit).is_parked());
        let session = format!("s-{task}");
        (task, unit, session, monitor)
    }

    fn waiting(&self, task: &str) -> Value {
        let listed = self.call("list_queue", json!({}));
        let rows = listed["tasks"].as_array().unwrap();
        rows.iter().find(|t| t["id"] == *task).unwrap()["waiting"].clone()
    }

    fn question(&self, unit: &str, session: &str) {
        let message = NewMessage {
            coordinator: C.to_owned(),
            kind: MessageKind::Question,
            from_session: session.to_owned(),
            to_session: None,
            unit: Some(unit.to_owned()),
            request_id: "q1".to_owned(),
            reply_to: None,
            subject: "which way".to_owned(),
            body: String::new(),
            options: vec![],
            outcome: None,
            prs: vec![],
            event_type: None,
        };
        self.messages.insert(message, self.now).unwrap();
    }

    /// What `session`'s `read_inbox` gives.
    fn inbox(&self, unit: &str, session: &str) -> Value {
        let caller = Caller::Worker {
            unit: Box::new(self.unit(unit)),
            session: session.to_owned(),
        };
        serve_message(&self.message_env(), &caller, "read_inbox", "{}")
            .unwrap()
            .0
    }

    /// Lets a resume whose session never comes back run out of its three tries.
    fn give_up(&mut self) {
        *self.fake.dead.lock().unwrap() = true;
        for _ in 0..3 {
            self.look();
            self.now += 60;
        }
    }
}

#[test]
fn a_reported_worker_is_parked_after_its_turn_and_is_no_exit() {
    each(|w| {
        let (task, unit) = w.implementing();
        let session = format!("s-{task}");
        w.look();
        w.look();
        assert!(w.fake.called().is_empty(), "it implements");
        w.report(&unit);
        w.fake.state(&session, SessionState::Working);
        w.look();
        w.look();
        assert!(!w.unit(&unit).is_parked(), "its turn runs");
        w.fake.state(&session, SessionState::Idle);
        w.look();
        assert!(!w.unit(&unit).is_parked(), "one look");
        w.look();
        assert_eq!(w.fake.called(), [format!("stop {session}")]);
        assert_eq!(w.unit(&unit).parking.at, Some(1_000));
        w.look();
        assert!(w.fake.called().is_empty(), "stopped once");

        // Not exited, not gone, not stuck, and no load on its daemon.
        let snapshot = w.runtime.block_on(w.fake.list());
        let stopped = stopped_sessions(&snapshot);
        assert_eq!(stopped, std::slice::from_ref(&session));
        assert!(settle_exited(&w.message_env(), &stopped)
            .unwrap()
            .is_empty());
        let mut missing = BTreeSet::from([session.clone()]);
        let mut without = snapshot.clone();
        without.sessions.clear();
        let units = w.units.units().unwrap();
        assert!(gone_sessions(&without, &units, &mut missing).is_empty());
        let reservations = SqlReservationStore::new(w.db.clone(), TenantId::default());
        let mut candidates = [micold_core::orchestrator::placement::Candidate {
            daemon: "d1".to_owned(),
            healthy: true,
            current_version: true,
            headroom: true,
            load: 0,
            placements: Default::default(),
            clonable: Default::default(),
        }];
        let facts = Default::default();
        apply_room(&mut candidates, &facts, &w.units, &reservations, w.now).unwrap();
        assert_eq!(candidates[0].load, 0);
        assert_eq!(w.unit(&unit).record.state, UnitState::Running);
        assert!(w.queue.get(&task).unwrap().unwrap().blocks().is_empty());
    });
}

/// A session row as the daemon's watch reads it.
fn summary(session: SessionId, at: i64) -> micold_core::protocol::messages::SessionSummary {
    micold_core::protocol::messages::SessionSummary {
        daemon: Default::default(),
        id: session,
        worktree_dir: None,
        title: micold_core::session::SessionLabel::Pending,
        lifecycle: WireLifecycle::Running,
        activity: ActivitySignal::Unknown,
        provider: micold_core::session::AiCli::ClaudeCode,
        kind: Default::default(),
        permission_mode: Default::default(),
        auto_unavailable: false,
        model: Default::default(),
        effort: Default::default(),
        env_received: Vec::new(),
        binding_notice: None,
        lost_to_oom: false,
        context_tokens: None,
        last_activity_at: Some(at),
        input_serial: 0,
        live_shells: Vec::new(),
        attention_seq: 0,
        unread: false,
        origin: None,
        agents: Vec::new(),
        main: false,
        paused_on_user: false,
        hook_activity: None,
    }
}

#[test]
fn a_parked_unit_is_on_no_ladder_and_never_stuck() {
    each(|w| {
        let session = SessionId::new();
        let new = NewUnit::new("a", "b", "d1")
            .unwrap()
            .for_coordinator(CoordinatorId::new(C))
            .with_session(session.0.to_string());
        let unit = w.units.start_unit(new).unwrap().record.id;
        let supervisor = UnitSupervisor::new(3, 60);
        let at = |now| MessageEnv {
            now,
            ..w.message_env()
        };
        w.queue.park_unit(&unit, w.now).unwrap();
        let mut row = summary(session, 0);
        assert_eq!(
            supervisor.observe(&at(1_000), "d1", &row),
            UnitAction::None,
            "silent for longer than the window"
        );
        row.lifecycle = WireLifecycle::Restarting { attempts: 2 };
        assert_eq!(supervisor.observe(&at(1_000), "d1", &row), UnitAction::None);
        assert_eq!(supervisor.ladder(unit.as_str()).failures, 0);
        // It runs again: the clock starts at that moment.
        w.queue.unpark_unit(&unit).unwrap();
        let row = summary(session, 0);
        assert_eq!(supervisor.observe(&at(1_010), "d1", &row), UnitAction::None);
        assert!(matches!(
            supervisor.observe(&at(1_100), "d1", &row),
            UnitAction::Emit(_)
        ));
    });
}

#[test]
fn failed_checks_resume_the_session_once_and_type_its_message() {
    each(|w| {
        let (task, unit, session, monitor) = w.parked();
        w.read(&monitor, "h1", Ci::Failing);
        // Two runs see the same return: the claim lets one restart it.
        w.fake.state(&session, SessionState::Stopped);
        *w.fake.dead.lock().unwrap() = true;
        w.look();
        w.look();
        assert_eq!(w.fake.called(), [format!("restart {session}")]);
        assert_eq!(w.unit(&unit).parking.resume_started_at, Some(1_000));
        w.fake.state(&session, SessionState::Idle);
        let typed = w.look();
        assert_eq!(typed.len(), 1, "{typed:?}");
        assert_eq!(typed[0].session.as_deref(), Some(session.as_str()));
        assert_eq!(w.unit(&unit).parking, Default::default());
        let inbox = w.inbox(&unit, &session);
        assert_eq!(inbox["events"][0]["type"], "returned", "{inbox}");
        assert_eq!(w.queue.get(&task).unwrap().unwrap().bounces, 1);
        w.look();
        w.look();
        assert!(w.fake.called().is_empty(), "it works again");
    });
}

#[test]
fn a_return_without_room_on_the_machine_waits_and_says_so() {
    each(|mut w| {
        let (task, unit, session, monitor) = w.parked();
        w.read(&monitor, "h1", Ci::Failing);
        w.room = false;
        w.look();
        assert!(w.fake.called().is_empty());
        assert_eq!(
            w.waiting(&task),
            serde_json::to_value(WaitCause::Machine).unwrap()
        );
        w.room = true;
        w.look();
        assert_eq!(w.fake.called(), [format!("restart {session}")]);
        assert_eq!(w.waiting(&task), Value::Null);
        w.look();
        assert!(!w.unit(&unit).is_parked());
    });
}

#[test]
fn a_session_that_does_not_come_back_is_replaced_and_the_new_one_reads_its_messages() {
    each(|mut w| {
        let (task, unit, session, monitor) = w.parked();
        w.question(&unit, &session);
        w.read(&monitor, "h1", Ci::Failing);
        w.give_up();
        assert_eq!(
            w.fake.called(),
            vec![format!("restart {session}"); 3],
            "one try a minute"
        );
        w.look();
        let calls = w.fake.called();
        assert_eq!(calls[0], format!("create d1:a d1:{}", task_branch(&task)));
        assert!(calls[1].starts_with("prompt s-new: "), "{calls:?}");
        for part in ["do the thing", "first this", "read_inbox"] {
            assert!(calls[1].contains(part), "{part}: {}", calls[1]);
        }
        let u = w.unit(&unit);
        assert_eq!(u.session_id.as_deref(), Some("s-new"));
        assert_eq!(u.parking, Default::default());
        let env = w.message_env();
        let typed = answer(
            &env,
            C,
            "q1",
            &AnsweredBy::Coordinator,
            "coordinator",
            "left",
        );
        typed.unwrap();
        let inbox = w.inbox(&unit, "s-new");
        assert_eq!(inbox["events"][0]["type"], "returned", "{inbox}");
        assert_eq!(inbox["answers"][0]["body"], "left", "{inbox}");
    });
}

#[test]
fn a_crash_between_the_new_session_and_the_store_takes_that_session() {
    each(|mut w| {
        let (task, unit, session, monitor) = w.parked();
        w.read(&monitor, "h1", Ci::Failing);
        w.give_up();
        w.fake.place("s-left", &task_branch(&task));
        w.fake.called();
        w.look();
        let calls = w.fake.called();
        assert!(!calls.iter().any(|c| c.starts_with("create")), "{calls:?}");
        assert_eq!(w.unit(&unit).session_id.as_deref(), Some("s-left"));
        // An answer stored for the old session meanwhile arrives.
        let late = NewMessage {
            coordinator: C.to_owned(),
            kind: MessageKind::Answer,
            from_session: "user:jo".to_owned(),
            to_session: Some(session),
            unit: Some(unit.clone()),
            request_id: "reply:x".to_owned(),
            reply_to: None,
            subject: String::new(),
            body: "right".to_owned(),
            options: vec![],
            outcome: None,
            prs: vec![],
            event_type: None,
        };
        w.messages.insert(late, w.now).unwrap();
        let typed = w.look();
        assert_eq!(typed.len(), 1, "{typed:?}");
        assert_eq!(typed[0].session.as_deref(), Some("s-left"));
        let inbox = w.inbox(&unit, "s-left");
        assert_eq!(inbox["answers"][0]["body"], "right", "{inbox}");
    });
}

#[test]
fn a_workspace_that_is_gone_blocks_the_item_until_it_is_back() {
    each(|w| {
        let (task, _, session, _) = w.parked();
        let set = |status| w.fake.snapshot.lock().unwrap().locations[0].status = status;
        let blocks = || w.queue.get(&task).unwrap().unwrap().blocks();
        set(LocationStatus::Missing);
        w.look();
        assert!(blocks().is_empty(), "one look");
        w.look();
        assert_eq!(blocks(), [BlockCause::WorkspaceLost].into());
        advance(&w.env(), &Projects::default()).unwrap();
        assert_eq!(blocks(), [BlockCause::WorkspaceLost].into());
        set(LocationStatus::Clean);
        w.look();
        assert!(blocks().is_empty(), "{session}");
    });
}

#[test]
fn a_pointer_that_was_never_typed_is_typed_once_its_session_is_resumed() {
    each(|w| {
        let (_, unit, session, monitor) = w.parked();
        w.read(&monitor, "h1", Ci::Failing);
        // Told while parked: the message says that a pointer is due.
        let all = w.messages.list(C).unwrap();
        let mine = |s: &Option<String>| s.as_deref() == Some(session.as_str());
        let due = all.iter().filter(|(m, _)| mine(&m.message.to_session));
        assert!(due.clone().count() > 0 && due.clone().all(|(_, s)| s.pointer_pending));
        for (m, _) in due {
            let read = StatePatch {
                acked_at: Some(w.now),
                ..Default::default()
            };
            w.messages.patch(&m.id, &read).unwrap();
        }
        w.look();
        let typed = w.look();
        assert_eq!(typed.len(), 1, "nothing to read: it is told to go on");
        assert!(typed[0].text.contains("IMPLEMENT"), "{typed:?}");
        assert!(!w.unit(&unit).is_parked());
        assert_eq!(UnitId::new(unit.clone()).as_str(), unit);
    });
}
