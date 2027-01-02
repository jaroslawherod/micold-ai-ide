//! Parking, resuming and replacing the sessions of the board's workers (#2814 M2, T030), over the
//! SQL stores of both dialects and a directory that keeps its sessions in memory.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use futures_util::FutureExt;
use micold_core::coordination::board::{
    BlockCause, DecisionKind, HostNeed, ItemState, Outside, Pool, PoolRoom, PrResult, Slot,
    WaitCause,
};
use micold_core::coordination::coordinator::{SessionPicks, WorkerSession};
use micold_core::coordination::message::{
    AnsweredBy, Insert, MessageKind, MessageStore, NewMessage, StatePatch,
};
use micold_core::coordination::pr_monitor::{Ci, Mergeable, PrDetails, PrRead, PrState, Review};
use micold_core::coordination::unit::{CoordinatorId, NewUnit, StoredUnit, UnitId, UnitState};
use micold_core::coordination::work_order::TaskId;
use micold_core::coordination::worker_pod::{Accepted, WorkerRecord};
use micold_core::fleet::facts::DaemonFacts;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore;
use micold_core::platform::client_api::messages::{
    ContentEntry, Daemon, DaemonStatus, ErrorCode, Location, LocationStatus, NewSessionKind,
    ProcessState, Project, RequestBody, Session, SessionKind, SessionState, Snapshot,
};
use micold_core::platform::protocol::messages::{
    ActivitySignal, OperationResult, TaskFlowRef, WireLifecycle,
};
use micold_core::sessions::session::SessionId;
use micold_orchestrator::coordination::board::{
    advance, record_plan, reported, tell_missed, Projects,
};
use micold_orchestrator::coordination::board_sessions::{needed_units, run, Looks, SessionsEnv};
use micold_orchestrator::coordination::board_store::{Loaded, Reads};
use micold_orchestrator::coordination::daemons::*;
use micold_orchestrator::coordination::decisions_store::NewDecision;
use micold_orchestrator::coordination::holds::{
    guard, units_at, wakes, worker_may_act, Named, OrderedBy,
};
use micold_orchestrator::coordination::host_room::{Look, Machine};
use micold_orchestrator::coordination::messages::{
    serve as serve_message, settle_exited, stopped_sessions, Answers, Caller, LostWatch,
    MessageEnv, Pointer,
};
use micold_orchestrator::coordination::messages_store::SqlMessageStore;
use micold_orchestrator::coordination::operations::{answer_question, report_not_ready};
use micold_orchestrator::coordination::outbox::Outbox;
use micold_orchestrator::coordination::placing::apply_room;
use micold_orchestrator::coordination::pr_monitors_store::{Registered, SqlPrStore};
use micold_orchestrator::coordination::pr_watch::{apply_read, PrEnv};
use micold_orchestrator::coordination::queue::{serve, task_branch, QueueEnv};
use micold_orchestrator::coordination::queue_store::SqlQueueStore;
use micold_orchestrator::coordination::reservations_store::SqlReservationStore;
use micold_orchestrator::coordination::task_flows_store::HandedFlow;
use micold_orchestrator::coordination::unit_supervision::{
    About, Telling, UnitAction, UnitSupervisor,
};
use micold_orchestrator::coordination::units_store::SqlUnitStore;
use micold_orchestrator::coordination::worker_pods_store::{Cluster, Inserted, SqlWorkerPodStore};
use micold_orchestrator::fleet::directory::{ApiError, CreateOptions};
use micold_orchestrator::fleet::link_start::{root_name, WorkspaceAsk};
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::workspaces::projects_store::SqlProjectStore;
use serde_json::{json, Value};

use super::board::{d1_looks, report_ms};
use super::store_support::{dialect_handles, text_rows};
use super::support::claim;

/// The coordinator whose row starting a unit makes.
pub(super) const C: &str = micold_core::coordination::unit::IMPLICIT_COORDINATOR;

/// The directory of one daemon, `d1`, whose sessions stop and start at once unless told not to.
#[derive(Default)]
pub(super) struct Fake {
    pub(super) snapshot: Mutex<Snapshot>,
    calls: Mutex<Vec<String>>,
    /// A restart that does not bring the session back.
    dead: Mutex<bool>,
    /// A session that takes no prompt.
    pub(super) deaf: Mutex<bool>,
    /// A create whose answer is lost: the session is there.
    cut: Mutex<bool>,
    /// A stop that gets no answer: the session runs on.
    stuck: Mutex<bool>,
    /// Runs while a stop is asked for.
    at_stop: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    /// What each new session was asked to run on.
    on: Mutex<Vec<(Option<String>, Option<String>)>>,
    /// The workspace that was laid out for a new session.
    asked: Mutex<Option<WorkspaceAsk>>,
    /// How often its sessions were listed.
    listed: Mutex<u32>,
}

impl Fake {
    pub(super) fn state(&self, session: &str, state: SessionState) {
        let mut snapshot = self.snapshot.lock().unwrap();
        let found = snapshot.sessions.iter_mut().find(|s| s.id == session);
        found.unwrap().state = state;
    }

    fn process(&self, session: &str, process: ProcessState) {
        let mut snapshot = self.snapshot.lock().unwrap();
        let found = snapshot.sessions.iter_mut().find(|s| s.id == session);
        found.unwrap().process = process;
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

    /// The workspace root `unit`, as a daemon lists it.
    fn root(&self, unit: &str) {
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.projects.push(Project {
            id: "d1:root".to_owned(),
            daemon_id: "d1".to_owned(),
            name: unit.to_owned(),
            clone: None,
            identity: "root".to_owned(),
            coordinator: Some(format!("workspace-{unit}")),
        });
        snapshot.locations.push(Location {
            id: "d1:root#".to_owned(),
            project_id: "d1:root".to_owned(),
            name: unit.to_owned(),
            branch: String::new(),
            is_default: true,
            status: LocationStatus::Clean,
            parent_id: None,
        });
    }

    pub(super) fn called(&self) -> Vec<String> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }

    fn call(&self, text: String) {
        self.calls.lock().unwrap().push(text);
    }
}

/// The flow of `task`.
fn flow_of(task: &str) -> HandedFlow {
    HandedFlow {
        flow: TaskFlowRef {
            task: TaskId::new(task),
            digest: "d1ge57".to_owned(),
        },
        bundle: "{}".to_owned(),
        context: "{}".to_owned(),
    }
}

fn session_row(id: &str, location: &str) -> Session {
    serde_json::from_value(json!({
        "id": id, "location_id": location, "name": "claude", "kind": "structured",
        "state": "idle", "reachable": true,
    }))
    .unwrap()
}

impl ListSessions for Fake {
    fn list(&self) -> BoxFuture<'_, Snapshot> {
        *self.listed.lock().unwrap() += 1;
        let snapshot = self.snapshot.lock().unwrap().clone();
        async move { snapshot }.boxed()
    }
}

impl ReadSession for Fake {
    fn read_session<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a str,
    ) -> BoxFuture<'a, Result<Vec<ContentEntry>, ApiError>> {
        async { Ok(Vec::new()) }.boxed()
    }
}

impl StopSession for Fake {
    fn stop_session<'a>(
        &'a self,
        _: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.call(format!("stop {session}"));
        if let Some(look) = &*self.at_stop.lock().unwrap() {
            // The stores refuse a caller inside a runtime.
            std::thread::scope(|s| s.spawn(look).join().unwrap());
        }
        if *self.stuck.lock().unwrap() {
            return async { Err(ApiError::new(ErrorCode::Timeout, "no answer")) }.boxed();
        }
        self.state(session, SessionState::Stopped);
        async { Ok(()) }.boxed()
    }
}

impl RestartSession for Fake {
    fn restart_session<'a>(
        &'a self,
        _: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.call(format!("restart {session}"));
        let dead = *self.dead.lock().unwrap();
        self.state(
            session,
            [SessionState::Idle, SessionState::Stopped][usize::from(dead)],
        );
        async { Ok(()) }.boxed()
    }
}

impl HandFlow for Fake {
    fn put_task_flow<'a>(
        &'a self,
        _: &'a str,
        flow: &'a HandedFlow,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.call(format!("flow {}", flow.flow.digest));
        async { Ok(()) }.boxed()
    }
}

impl LayOutWorkspace for Fake {
    fn provision_workspace<'a>(
        &'a self,
        _: &'a str,
        ask: WorkspaceAsk,
    ) -> BoxFuture<'a, Result<OperationResult, ApiError>> {
        let new = SessionId::from_uuid(uuid::Uuid::from_u128(7));
        let digest = ask.flow.as_ref().map(|flow| flow.digest.clone());
        self.call(format!(
            "lay out {} for {:?} by {digest:?}",
            ask.name, ask.project
        ));
        *self.asked.lock().unwrap() = Some(ask);
        let cut = *self.cut.lock().unwrap();
        async move {
            if cut {
                return Err(ApiError::new(ErrorCode::Timeout, "no answer"));
            }
            Ok(OperationResult::WorkspaceProvisioned {
                session: new,
                plan: Default::default(),
            })
        }
        .boxed()
    }
}

impl OpenSession for Fake {
    fn create_session<'a>(
        &'a self,
        _: &'a str,
        project: &'a str,
        location: &'a str,
        _: &'a NewSessionKind,
        options: CreateOptions<'a>,
    ) -> BoxFuture<'a, Result<String, ApiError>> {
        assert!(options.prompt.is_none(), "the prompt follows the store");
        let by = options
            .flow
            .map(|flow| format!(" by {}", flow.digest))
            .unwrap_or_default();
        self.call(format!("create {project} {location}{by}"));
        let picks = options.picks.expect("what it runs on");
        self.on.lock().unwrap().push(picks.to_stored());
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.sessions.push(session_row("s-new", location));
        let made = match *self.cut.lock().unwrap() {
            true => Err(ApiError::new(ErrorCode::Timeout, "no answer")),
            false => Ok("s-new".to_owned()),
        };
        async { made }.boxed()
    }
}

impl SendPrompt for Fake {
    fn send_prompt<'a>(
        &'a self,
        _: &'a str,
        session: &'a str,
        text: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        if *self.deaf.lock().unwrap() {
            self.call(format!("unheard {session}"));
            return async { Err(ApiError::new(ErrorCode::Timeout, "no answer")) }.boxed();
        }
        self.call(format!("prompt {session}: {text}"));
        async { Ok(()) }.boxed()
    }
}

mod hand_off;

pub(super) struct World {
    db: Arc<StoreHandle>,
    pub(super) queue: SqlQueueStore,
    pub(super) messages: SqlMessageStore,
    prs: SqlPrStore,
    pub(super) units: SqlUnitStore,
    pub(super) outbox: Outbox,
    looks: Looks,
    pub(super) fake: Fake,
    pub(super) runtime: tokio::runtime::Runtime,
    room: bool,
    /// The flow of its task.
    flow: Option<HandedFlow>,
    /// Whether a task keeps the flow that its start stored, and so has a hand-off once it is Done (#3060).
    hands_off: bool,
    /// The units whose session was seen live again.
    up: Mutex<Vec<String>>,
    pub(super) now: i64,
}

pub(super) fn each(case: impl Fn(World)) {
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
            flow: None,
            hands_off: false,
            up: Mutex::default(),
            now: 1_000,
        });
    }
}

impl World {
    pub(super) fn env(&self) -> QueueEnv<'_> {
        QueueEnv {
            queue: &self.queue,
            messages: &self.messages,
            units: &self.units,
            outbox: &self.outbox,
            now: self.now,
            yields_to: None,
        }
    }

    pub(super) fn message_env(&self) -> MessageEnv<'_> {
        MessageEnv {
            messages: &self.messages,
            units: &self.units,
            now: self.now,
        }
    }

    fn call(&self, tool: &str, args: Value) -> Value {
        self.told(tool, args).0
    }

    /// [`Self::call`], with the pointers it made.
    pub(super) fn told(&self, tool: &str, args: Value) -> (Value, Vec<Pointer>) {
        serve(
            &self.env(),
            C,
            &["a".to_owned()],
            &|p| Some(p.to_owned()),
            &|_| vec!["repo".to_owned()],
            tool,
            &args.to_string(),
        )
        .unwrap()
    }

    /// A task of project `a` and its worker, which was just made.
    pub(super) fn starting(&self) -> (String, String) {
        let made = self.call(
            "enqueue_task",
            json!({"project": "a", "title": "one", "brief": "do the thing"}),
        );
        let task = made["id"].as_str().unwrap().to_owned();
        claim(&self.env(), C, &["a".to_owned()], &task, false).unwrap();
        if !self.hands_off {
            self.forget_flows();
        }
        let session = format!("s-{task}");
        let new = NewUnit::new("a", task_branch(&task), "d1")
            .unwrap()
            .for_coordinator(CoordinatorId::new(C))
            .with_session(&session);
        let unit = self.units.start_unit(new).unwrap().record.id;
        (task, unit.as_str().to_owned())
    }

    /// The tasks so far started before there were flows.
    fn forget_flows(&self) {
        let forget = sqlx::query("DELETE FROM task_flows").execute(self.db.pool());
        self.runtime.block_on(forget).unwrap();
    }

    /// The worker of `task` is there, live in its workspace.
    pub(super) fn link(&self, task: &str, unit: &str) {
        self.queue.link_unit(task, unit).unwrap();
        self.fake.place(&format!("s-{task}"), &task_branch(task));
    }

    /// A task of project `a` whose worker implements, live in its workspace.
    pub(super) fn implementing(&self) -> (String, String) {
        let (task, unit) = self.starting();
        self.link(&task, &unit);
        record_plan(&self.env(), &unit, "first this").unwrap();
        // It read that IMPLEMENT is open.
        for (m, _) in self.messages.list(C).unwrap() {
            let read = StatePatch {
                acked_at: Some(self.now),
                ..Default::default()
            };
            self.messages.patch(&m.id, &read).unwrap();
        }
        (task, unit)
    }

    fn report(&self, unit: &str) -> String {
        self.report_told(unit).0
    }

    /// [`Self::report`], with the pointers it made.
    pub(super) fn report_told(&self, unit: &str) -> (String, Vec<Pointer>) {
        let made = self
            .prs
            .register(C, "a", "repo", 12, Some(unit), self.now)
            .unwrap();
        let Registered::Monitor(m) = made else {
            panic!("watched elsewhere");
        };
        let pointers = reported(&self.env(), unit, report_ms()).unwrap();
        (m.id, pointers)
    }

    fn read(&self, monitor: &str, head: &str, ci: Ci) {
        self.read_as(monitor, PrState::Open, head, ci);
    }

    fn read_as(&self, monitor: &str, state: PrState, head: &str, ci: Ci) {
        let m = self.prs.get(monitor).unwrap().unwrap();
        let read = PrRead::Read {
            state,
            ci,
            failing_checks: vec![],
            review: Review::None,
            head: Some(head.to_owned()),
            branch: None,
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
            facts: &micold_orchestrator::coordination::operations::judge_report::NoFacts,
        };
        apply_read(&env, &m, &read).unwrap();
        advance(&self.env(), &Projects::default()).unwrap();
    }

    fn change(&self, f: impl FnOnce(&mut Loaded)) {
        let reads = Reads {
            units: &self.units.units().unwrap(),
            selections: &Default::default(),
            registry: None,
            removed: None,
            lost: None,
            back: None,
            daemons: None,
            fresh: false,
            now: self.now,
        };
        self.queue.change(reads, f).unwrap();
    }

    /// An item decided as `kind` as soon as its checks passed, and carried out, before any look at
    /// its worker: the unit and its session. The merge gate closed the unit.
    fn decided(&self, kind: DecisionKind) -> (String, String) {
        let (task, unit) = self.implementing();
        self.decide(&task, &unit, kind);
        (unit, format!("s-{task}"))
    }

    fn decide(&self, task: &str, unit: &str, kind: DecisionKind) {
        let monitor = self.report(unit);
        self.read(&monitor, "h1", Ci::Passing);
        let new = NewDecision {
            id: "d1".to_owned(),
            kind,
            by: Some(("ann".to_owned(), "Ann".to_owned())),
            note: (!kind.merges()).then(|| "do it over".to_owned()),
            heads: vec![("repo".to_owned(), 12, "h1".to_owned())],
        };
        self.change(|b| b.decide(task, new, self.now).unwrap());
        if kind.merges() {
            self.change(|b| {
                b.edit_decision(task, |d| {
                    d.decision.heads[0].result = Some(PrResult::Merged);
                });
            });
            self.read_as(&monitor, PrState::Merged, "h1", Ci::Passing);
        }
        let ended = !self.queue.get(task).unwrap().unwrap().is_open();
        assert_eq!(ended, kind != DecisionKind::RejectTodo);
        let id = self.unit(unit).record.id;
        self.units.set_state(&id, UnitState::Done).unwrap();
    }

    pub(super) fn look(&self) -> Vec<Pointer> {
        let env = SessionsEnv {
            queue: self.env(),
            directory: &self.fake,
            handle: self.runtime.handle(),
            looks: &self.looks,
            room: &|_| self.room,
            flow_of: &|_| Ok(self.flow.clone()),
            worker_model: &|coordinator| {
                assert_eq!(coordinator, C);
                SessionPicks::stored(Some("haiku".to_owned()), None).model
            },
            came_up: &|unit| self.up.lock().unwrap().push(unit.to_owned()),
        };
        run(&env).unwrap().0
    }

    /// The two looks that a session needs to count as live again; what they called.
    fn looks(&self) -> Vec<String> {
        assert!(self.look().is_empty());
        assert_eq!(self.fake.called(), Vec::<String>::new(), "one look");
        assert!(self.look().is_empty());
        self.fake.called()
    }

    fn blocks(&self, task: &str) -> BTreeSet<BlockCause> {
        self.queue.get(task).unwrap().unwrap().blocks()
    }

    /// How many `item_blocked` events the coordinator has.
    fn told_blocked(&self) -> usize {
        let all = self.messages.list(C).unwrap();
        let blocked = |t: &Option<String>| t.as_deref() == Some("item_blocked");
        all.iter()
            .filter(|(m, _)| blocked(&m.message.event_type))
            .count()
    }

    pub(super) fn unit(&self, unit: &str) -> StoredUnit {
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

    /// The worker of `unit` has a pod of its own and was started on `picks`.
    fn in_pod(&self, task: &str, unit: &str, picks: SessionPicks) {
        let projects = SqlProjectStore::new(self.db.clone(), TenantId::default());
        projects.ensure("a", "d1", "/a").unwrap();
        let start = Accepted {
            unit: unit.to_owned(),
            coordinator: C.to_owned(),
            project: "a".to_owned(),
            branch: task_branch(task),
            worktree: task.to_owned(),
            task: Some(task.to_owned()),
            start_id: format!("start-{unit}"),
            has_prompt: true,
            session: WorkerSession {
                picks,
                ..WorkerSession::default()
            },
        };
        let cluster = Cluster {
            limit: 9,
            ..Cluster::default()
        };
        let pods = SqlWorkerPodStore::new(self.db.clone(), TenantId::default());
        let row = WorkerRecord::accepted(start, self.now);
        assert_eq!(pods.insert(&row, &cluster).unwrap(), Inserted::Done);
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
    pub(super) fn inbox(&self, unit: &str, session: &str) -> Value {
        let caller = Caller::Worker {
            unit: Box::new(self.unit(unit)),
            session: session.to_owned(),
        };
        serve_message(&self.env(), &caller, "read_inbox", "{}")
            .unwrap()
            .0
    }

    /// Lets a resume whose session never comes back run out of its three tries.
    /// The work of `unit` spans two repositories: their labels and locations.
    fn over_two(&self, unit: &str) -> Value {
        let sources = json!([["api", "d1:api#f"], ["web", "d1:web#f"]]);
        let workspace =
            json!({"repositories": ["api", "web"], "harness": "web", "sources": sources});
        let stored = self.db.block_on(async {
            sqlx::query("UPDATE units SET workspace = $1 WHERE id = $2")
                .bind(workspace.to_string())
                .bind(unit.to_owned())
                .execute(self.db.pool())
                .await
        });
        assert_eq!(stored.unwrap().unwrap().rows_affected(), 1);
        sources
    }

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
        assert!(settle_exited(&w.message_env(), &stopped, &BTreeSet::new())
            .unwrap()
            .is_empty());
        let mut without = snapshot.clone();
        without.sessions.clear();
        let units = w.units.units().unwrap();
        let (mut watch, held) = (
            LostWatch::default(),
            Answers::from([("d1".to_owned(), BTreeSet::new())]),
        );
        for _ in 0..2 {
            assert!(watch.look(&without, &units, &held, 1_000).is_empty());
        }
        let reservations = SqlReservationStore::new(w.db.clone(), TenantId::default());
        let mut candidates = [micold_core::coordination::placement::Candidate {
            daemon: "d1".to_owned(),
            healthy: true,
            current_version: true,
            headroom: true,
            load: 0,
            placements: Default::default(),
            clonable: Default::default(),
            git_author: Some(false),
        }];
        let facts = Default::default();
        apply_room(&mut candidates, &facts, &w.units, &reservations, w.now).unwrap();
        assert_eq!(candidates[0].load, 0);
        assert_eq!(w.unit(&unit).record.state, UnitState::Running);
        assert!(w.queue.get(&task).unwrap().unwrap().blocks().is_empty());
    });
}

/// FR-030: an owner who decides within seconds is faster than the parking, which waits for two looks.
/// Seen on kind (K3): the merged item's worker ran on and held its daemon's only slot.
#[test]
fn the_worker_of_an_item_that_was_decided_before_it_was_parked_is_stopped_once() {
    for kind in [
        DecisionKind::Approve,
        DecisionKind::RejectClose,
        DecisionKind::RejectTodo,
    ] {
        each(|w| {
            let (unit, session) = w.decided(kind);
            w.fake.state(&session, SessionState::Working);
            w.look();
            w.look();
            assert!(w.fake.called().is_empty(), "{kind:?}: its turn runs");
            w.fake.state(&session, SessionState::Idle);
            assert_eq!(w.looks(), [format!("stop {session}")], "{kind:?}");
            w.look();
            assert_eq!(w.unit(&unit).record.state, UnitState::Done);

            // A user may start it again to look around: it is not stopped a second time.
            w.fake.state(&session, SessionState::Idle);
            w.look();
            w.look();
            assert!(w.fake.called().is_empty(), "{kind:?}: stopped once");
        });
    }
}

/// #3060 FR-013: the worker that found its task not ready is over once its turn ended, although the task is
/// open and nobody decided it.
#[test]
fn the_worker_of_a_task_that_was_not_ready_is_stopped_once() {
    each(|w| {
        let (task, unit) = w.starting();
        w.link(&task, &unit);
        let session = format!("s-{task}");
        w.fake.state(&session, SessionState::Working);
        report_not_ready::run(&w.env(), &w.unit(&unit), vec!["a goal".to_owned()]).unwrap();
        w.look();
        w.look();
        assert!(w.fake.called().is_empty(), "its turn runs");
        w.fake.state(&session, SessionState::Idle);
        assert_eq!(w.looks(), [format!("stop {session}")]);
        assert!(w.unit(&unit).is_parked());
        // A user may start it again to look around: it is not stopped a second time.
        w.fake.state(&session, SessionState::Idle);
        w.look();
        w.look();
        assert!(w.fake.called().is_empty(), "stopped once");
    });
}

/// FR-030: a merge on GitHub ends the item too. The merge gate closes its unit (#2915 FR-035); its
/// session is stopped also before that.
#[test]
fn the_worker_of_an_item_that_was_merged_on_github_is_parked_before_its_unit_is_closed() {
    each(|w| {
        let (task, unit) = w.implementing();
        let session = format!("s-{task}");
        let monitor = w.report(&unit);
        w.fake.state(&session, SessionState::Working);
        w.read_as(&monitor, PrState::Merged, "h1", Ci::Passing);
        assert!(!w.queue.get(&task).unwrap().unwrap().is_open());
        w.look();
        w.look();
        assert!(w.fake.called().is_empty(), "its turn runs");
        w.fake.state(&session, SessionState::Idle);
        assert_eq!(w.looks(), [format!("stop {session}")]);
        assert_eq!(w.unit(&unit).record.state, UnitState::Running);
        assert!(w.unit(&unit).is_parked());
        // A user may start it again to look around: it is not stopped a second time.
        w.fake.state(&session, SessionState::Idle);
        w.look();
        w.look();
        assert!(w.fake.called().is_empty(), "stopped once");
    });
}

#[test]
fn only_the_worker_of_an_item_that_is_over_is_stopped() {
    each(|w| {
        let (closed, over) = w.decided(DecisionKind::Approve);
        // Idle too, and its item is open.
        let (task, unit) = w.implementing();
        // Its coordinator closed it by its own word: no decision was carried out, and it is over too.
        let (other, ended) = w.implementing();
        w.units
            .set_state(&UnitId::new(&ended), UnitState::Done)
            .unwrap();
        advance(&w.env(), &Projects::default()).unwrap();
        assert!(!w.queue.get(&other).unwrap().unwrap().is_open());
        let mut stopped = w.looks();
        stopped.sort();
        let mut expected = [format!("stop {over}"), format!("stop s-{other}")];
        expected.sort();
        assert_eq!(stopped, expected);
        for _ in 0..3 {
            w.look();
        }
        assert_eq!(w.fake.called(), Vec::<String>::new());
        for id in [&closed, &ended] {
            assert!(w.unit(id).is_parked());
        }
        assert!(!w.unit(&unit).is_parked(), "{task} is open");
    });
}

/// The coordinator hears of the merge and closes the unit while the worker is still in its turn.
#[test]
fn a_worker_whose_unit_was_closed_during_its_last_turn_is_stopped_once() {
    each(|w| {
        let (task, unit) = w.implementing();
        let session = format!("s-{task}");
        let monitor = w.report(&unit);
        w.fake.state(&session, SessionState::Working);
        w.read_as(&monitor, PrState::Merged, "h1", Ci::Passing);
        w.look();
        let caller = Caller::Coordinator {
            id: C.to_owned(),
            session: "s-c".to_owned(),
        };
        let args = json!({"session": session}).to_string();
        serve_message(&w.env(), &caller, "close_unit", &args).unwrap();
        w.look();
        w.look();
        assert!(w.fake.called().is_empty(), "its turn runs");
        w.fake.state(&session, SessionState::Idle);
        assert_eq!(w.looks(), [format!("stop {session}")]);
        assert_eq!(w.unit(&unit).record.state, UnitState::Done);
        assert!(w.unit(&unit).is_parked());
        w.fake.state(&session, SessionState::Idle);
        w.look();
        w.look();
        assert!(w.fake.called().is_empty(), "stopped once");
    });
}

/// The watch of the exits must know that a stop is on purpose before the session is down.
#[test]
fn the_unit_of_a_finished_item_is_parked_before_its_session_is_stopped() {
    each(|w| {
        for closed in [false, true] {
            let (task, unit) = w.implementing();
            let monitor = w.report(&unit);
            w.read_as(&monitor, PrState::Merged, "h1", Ci::Passing);
            if closed {
                w.units
                    .set_state(&UnitId::new(&unit), UnitState::Done)
                    .unwrap();
            }
            let parked = Arc::new(Mutex::new(Vec::new()));
            let (units, id, seen) = (
                SqlUnitStore::new(w.db.clone(), TenantId::default()),
                unit.clone(),
                parked.clone(),
            );
            *w.fake.at_stop.lock().unwrap() = Some(Box::new(move || {
                let all = units.units().unwrap();
                let unit = all.iter().find(|u| u.record.id.as_str() == id).unwrap();
                seen.lock().unwrap().push(unit.is_parked());
            }));
            assert_eq!(w.looks(), [format!("stop s-{task}")]);
            assert_eq!(*parked.lock().unwrap(), [true], "closed: {closed}");
        }
    });
}

/// A crash between the park and the stop (#2886).
#[test]
fn a_finished_items_worker_is_stopped_after_a_crash_between_park_and_stop() {
    each(|mut w| {
        for closed in [false, true] {
            let (task, unit) = w.implementing();
            let stop = format!("stop s-{task}");
            let monitor = w.report(&unit);
            w.read_as(&monitor, PrState::Merged, "h1", Ci::Passing);
            if closed {
                w.units
                    .set_state(&UnitId::new(&unit), UnitState::Done)
                    .unwrap();
            }
            *w.fake.at_stop.lock().unwrap() = Some(Box::new(|| panic!("the process ends")));
            w.look();
            let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.look()));
            assert!(crashed.is_err(), "closed: {closed}");
            w.fake.at_stop.clear_poison();
            *w.fake.at_stop.lock().unwrap() = None;
            w.fake.called();
            w.looks = Looks::default();
            assert_eq!(w.looks(), std::slice::from_ref(&stop), "closed: {closed}");
            assert!(w.unit(&unit).is_parked());
            w.look();
            w.look();
            assert!(w.fake.called().is_empty(), "closed: {closed}: stopped once");
        }
    });
}

/// #3011: the stop of a worker parked while its item was open is lost, and the item finishes before it
/// is made again.
#[test]
fn a_parked_workers_lost_stop_is_made_once_its_item_finishes() {
    for crash in [true, false] {
        each(|mut w| {
            let (task, unit) = w.implementing();
            let stop = format!("stop s-{task}");
            let monitor = w.report(&unit);
            if crash {
                *w.fake.at_stop.lock().unwrap() = Some(Box::new(|| panic!("the process ends")));
                w.look();
                let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.look()));
                assert!(crashed.is_err());
                w.fake.at_stop.clear_poison();
                *w.fake.at_stop.lock().unwrap() = None;
                w.fake.called();
            } else {
                *w.fake.stuck.lock().unwrap() = true;
                assert_eq!(w.looks(), std::slice::from_ref(&stop));
                *w.fake.stuck.lock().unwrap() = false;
            }
            assert!(w.unit(&unit).is_parked(), "crash: {crash}");
            // A later look, that has seen nothing yet.
            w.looks = Looks::default();
            w.read_as(&monitor, PrState::Merged, "h1", Ci::Passing);
            assert_eq!(w.looks(), std::slice::from_ref(&stop), "crash: {crash}");
            w.look();
            w.look();
            assert!(w.fake.called().is_empty(), "crash: {crash}: stopped once");
        });
    }
}

/// The same for the stop of a task on hold (#3011).
#[test]
fn a_held_workers_lost_stop_is_made_once_its_item_finishes() {
    each(|w| {
        let (task, unit) = w.implementing();
        let stop = format!("stop s-{task}");
        let monitor = w.report(&unit);
        *w.fake.stuck.lock().unwrap() = true;
        w.hold(&task);
        w.look();
        assert_eq!(w.fake.called(), std::slice::from_ref(&stop));
        assert!(w.unit(&unit).is_parked());
        *w.fake.stuck.lock().unwrap() = false;
        w.read_as(&monitor, PrState::Merged, "h1", Ci::Passing);
        assert_eq!(w.looks(), [stop]);
    });
}

/// A session that a user starts after the stop of a parked worker was made runs on when the item
/// finishes, also when the process ended right after that stop (#3011).
#[test]
fn a_session_started_again_after_a_parked_workers_stop_keeps_running() {
    for crash in [false, true] {
        each(|mut w| {
            let (task, unit) = w.implementing();
            let session = format!("s-{task}");
            let monitor = w.report(&unit);
            if crash {
                *w.fake.at_stop.lock().unwrap() = Some(Box::new(|| panic!("the process ends")));
                w.look();
                let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.look()));
                assert!(crashed.is_err());
                w.fake.at_stop.clear_poison();
                *w.fake.at_stop.lock().unwrap() = None;
                w.looks = Looks::default();
                // The stop was made, and a later look sees that.
                w.fake.state(&session, SessionState::Stopped);
                w.look();
                w.look();
            } else {
                assert_eq!(w.looks(), [format!("stop {session}")]);
            }
            w.fake.called();
            w.fake.state(&session, SessionState::Idle);
            w.read_as(&monitor, PrState::Merged, "h1", Ci::Passing);
            w.looks();
            w.looks();
            assert!(w.fake.called().is_empty(), "crash: {crash}");
            assert!(w.unit(&unit).is_parked(), "crash: {crash}");
        });
    }
}

#[test]
fn a_stop_of_a_finished_items_worker_that_fails_is_made_again() {
    each(|w| {
        for closed in [false, true] {
            let (task, unit) = w.implementing();
            let stop = format!("stop s-{task}");
            let monitor = w.report(&unit);
            w.read_as(&monitor, PrState::Merged, "h1", Ci::Passing);
            if closed {
                w.units
                    .set_state(&UnitId::new(&unit), UnitState::Done)
                    .unwrap();
            }
            *w.fake.stuck.lock().unwrap() = true;
            assert_eq!(w.looks(), std::slice::from_ref(&stop));
            assert!(!w.unit(&unit).is_parked(), "closed: {closed}: it runs on");
            *w.fake.stuck.lock().unwrap() = false;
            w.look();
            assert_eq!(w.fake.called(), [stop], "closed: {closed}");
            assert!(w.unit(&unit).is_parked());
            w.look();
            assert_eq!(w.fake.called(), Vec::<String>::new());
        }
    });
}

#[test]
fn the_daemons_are_not_asked_every_second_for_a_worker_that_is_still_in_its_last_turn() {
    each(|mut w| {
        let (_, session) = w.decided(DecisionKind::Approve);
        w.fake.state(&session, SessionState::Working);
        for second in 0..20 {
            w.now = 1_000 + second;
            w.look();
        }
        assert_eq!(*w.fake.listed.lock().unwrap(), 4);
        w.fake.state(&session, SessionState::Idle);
        for second in 20..30 {
            w.now = 1_000 + second;
            w.look();
        }
        assert_eq!(w.fake.called(), [format!("stop {session}")]);
    });
}

#[test]
fn a_worker_started_again_in_ci_is_told_nothing_and_parked() {
    each(|w| {
        let (task, unit) = w.implementing();
        let session = format!("s-{task}");
        w.report(&unit);
        w.units
            .set_state(&UnitId::new(&unit), UnitState::Stopped)
            .unwrap();
        advance(&w.env(), &Projects::default()).unwrap();
        assert_eq!(w.blocks(&task), [BlockCause::WorkerStopped].into());
        w.fake.state(&session, SessionState::Idle);
        assert!(w.look().is_empty());
        assert_eq!(w.look(), [], "it has nothing to go on with");
        assert_eq!(w.unit(&unit).record.state, UnitState::Running);
        assert!(w.blocks(&task).is_empty());
        assert_eq!(w.looks(), [format!("stop {session}")]);
    });
}

/// Its worker stopped while the workspace was away: the mark of the workspace is the one that shows.
#[test]
fn a_worker_started_again_after_its_workspace_came_back_is_told_to_go_on() {
    each(|w| {
        let (task, unit) = w.implementing();
        let session = format!("s-{task}");
        let set = |status| w.fake.snapshot.lock().unwrap().locations[0].status = status;
        set(LocationStatus::Missing);
        w.look();
        w.look();
        w.units
            .set_state(&UnitId::new(&unit), UnitState::Stopped)
            .unwrap();
        advance(&w.env(), &Projects::default()).unwrap();
        assert_eq!(w.blocks(&task), [BlockCause::WorkspaceLost].into());
        set(LocationStatus::Clean);
        w.fake.state(&session, SessionState::Stopped);
        w.look();
        w.fake.state(&session, SessionState::Idle);
        assert!(w.look().is_empty());
        assert!(w.look().is_empty());
        assert!(w.blocks(&task).is_empty());
        let sent = w.fake.called();
        assert_eq!(sent.len(), 1, "it is told to go on");
        assert!(
            sent[0].starts_with(&format!("prompt {session}:")),
            "{sent:?}"
        );
    });
}

/// A go-on whose first send fails is delivered by a later look, and once.
#[test]
fn a_go_on_that_failed_to_send_is_sent_later_and_once() {
    each(|w| {
        let (task, unit) = w.implementing();
        let session = format!("s-{task}");
        w.units
            .set_state(&UnitId::new(&unit), UnitState::Stopped)
            .unwrap();
        w.fake.state(&session, SessionState::Stopped);
        w.look();
        w.fake.state(&session, SessionState::Idle);
        *w.fake.deaf.lock().unwrap() = true;
        w.look();
        w.look();
        assert_eq!(w.fake.called(), [format!("unheard {session}")]);
        assert!(w.unit(&unit).parking.go_on_due, "the mark is stored");
        *w.fake.deaf.lock().unwrap() = false;
        w.look();
        let sent = w.fake.called();
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(
            sent[0].starts_with(&format!("prompt {session}:")),
            "{sent:?}"
        );
        assert!(!w.unit(&unit).parking.go_on_due);
        w.look();
        w.look();
        assert_eq!(w.fake.called(), Vec::<String>::new(), "not sent twice");
    });
}

/// A session row as the daemon's watch reads it.
fn summary(
    session: SessionId,
    at: i64,
) -> micold_core::platform::protocol::messages::SessionSummary {
    micold_core::platform::protocol::messages::SessionSummary {
        daemon: Default::default(),
        id: session,
        worktree_dir: None,
        title: micold_core::sessions::session::SessionLabel::Pending,
        lifecycle: WireLifecycle::Running,
        activity: ActivitySignal::Unknown,
        provider: micold_core::sessions::session::AiCli::ClaudeCode,
        kind: Default::default(),
        permission_mode: Default::default(),
        auto_unavailable: false,
        model: Default::default(),
        effort: Default::default(),
        env_received: Vec::new(),
        binding_notice: None,
        lost_to_oom: false,
        context_tokens: None,
        compactions: 0,
        reported_model: None,
        closing_question: None,
        run: None,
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
        interrupted_at: None,
        state_since: None,
        flow_missing: None,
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
        let outbox = Outbox::default();
        let see = |now, row: &micold_core::platform::protocol::messages::SessionSummary| {
            let env = MessageEnv {
                now,
                ..w.message_env()
            };
            let telling = Telling {
                outbox: &outbox,
                ran: &|_, _| true,
                about: &|_| Some(About::default()),
                look_up: &|_, _| (),
                seen_down: &|_| (),
            };
            supervisor.observe(&env, &telling, "d1", row)
        };
        w.queue.park_unit(&unit, w.now).unwrap();
        let mut row = summary(session, 0);
        assert_eq!(
            see(1_000, &row),
            UnitAction::None,
            "silent for longer than the window"
        );
        row.lifecycle = WireLifecycle::Restarting { attempts: 2 };
        assert_eq!(see(1_000, &row), UnitAction::None);
        assert_eq!(supervisor.ladder(unit.as_str()).failures, 0);
        let mut cut_off = summary(session, 0);
        cut_off.interrupted_at = Some(1);
        assert_eq!(see(1_000, &cut_off), UnitAction::None, "told of nothing");
        // It runs again: the clock starts at that moment.
        w.queue.unpark_unit(&unit).unwrap();
        let row = summary(session, 0);
        assert_eq!(see(1_010, &row), UnitAction::None);
        assert!(matches!(see(1_100, &row), UnitAction::Emit(_)));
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
        let typed = w.looks();
        assert_eq!(typed.len(), 1, "{typed:?}");
        assert!(
            typed[0].starts_with(&format!("prompt {session}: ")) && typed[0].contains("read_inbox"),
            "{typed:?}"
        );
        assert_eq!(w.unit(&unit).parking, Default::default());
        assert_eq!(*w.up.lock().unwrap(), [unit.as_str()]);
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
        w.looks();
        assert!(!w.unit(&unit).is_parked());
    });
}

/// #3060 (FR-015): the session that replaces one runs by the same flow, which its daemon has before.
#[test]
fn the_session_that_replaces_one_runs_by_the_flow_of_its_task() {
    each(|mut w| {
        let (task, _, _, monitor) = w.parked();
        w.flow = Some(flow_of(&task));
        w.read(&monitor, "h1", Ci::Failing);
        w.give_up();
        w.fake.called();
        w.look();
        let made = format!("create d1:a d1:{} by d1ge57", task_branch(&task));
        assert_eq!(w.fake.called(), ["flow d1ge57".to_owned(), made]);
    });
}

/// #3060: the session that replaces one over several repositories is started with all of them and with
/// the access of its project, as the first was; a bare session would run without both.
#[test]
fn the_session_that_replaces_one_over_several_repositories_is_laid_out_again() {
    each(|mut w| {
        let (task, unit, _, monitor) = w.parked();
        let sources = w.over_two(&unit);
        w.flow = Some(flow_of(&task));
        w.read(&monitor, "h1", Ci::Failing);
        w.give_up();
        w.fake.called();
        w.look();
        let name = format!("a / {}", task_branch(&task));
        let made = format!("lay out {name} for Some(\"a\") by Some(\"d1ge57\")");
        assert_eq!(w.fake.called(), ["flow d1ge57".to_owned(), made]);
        let asked = w.fake.asked.lock().unwrap().take().unwrap();
        assert_eq!(asked.unit, root_name(&name));
        assert_eq!((json!(asked.worktrees), &*asked.harness), (sources, "web"));
        assert!(asked.replaces && asked.first_prompt.is_empty());
        let new = uuid::Uuid::from_u128(7).to_string();
        assert_eq!(w.unit(&unit).session_id, Some(new));
    });
}

/// #3060: that session is made at the workspace's root. When the answer was lost it is found there, also
/// where the daemon does not know the replaced one any more, and no second one is made.
#[test]
fn a_new_session_over_several_repositories_whose_answer_was_lost_is_taken() {
    for replaced_is_listed in [true, false] {
        each(|mut w| {
            let (task, unit, session, monitor) = w.parked();
            w.over_two(&unit);
            w.flow = Some(flow_of(&task));
            w.fake
                .root(&root_name(&format!("a / {}", task_branch(&task))));
            {
                let mut snapshot = w.fake.snapshot.lock().unwrap();
                let old = snapshot.sessions.iter_mut().find(|s| s.id == session);
                old.unwrap().location_id = "d1:root#".to_owned();
            }
            w.read(&monitor, "h1", Ci::Failing);
            w.give_up();
            if !replaced_is_listed {
                w.fake.snapshot.lock().unwrap().sessions.clear();
            }
            w.fake.called();
            *w.fake.cut.lock().unwrap() = true;
            w.look();
            assert_eq!(
                w.fake.called().len(),
                2,
                "{replaced_is_listed}: the flow, and one is made"
            );
            assert_eq!(w.unit(&unit).session_id, Some(session.clone()));

            let new = uuid::Uuid::from_u128(7).to_string();
            let made = session_row(&new, "d1:root#");
            w.fake.snapshot.lock().unwrap().sessions.push(made);
            w.now += 60;
            w.look();
            assert_eq!(w.fake.called(), Vec::<String>::new(), "no second one");
            assert_eq!(w.unit(&unit).session_id, Some(new));
        });
    }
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
        let made = format!("create d1:a d1:{}", task_branch(&task));
        assert_eq!(w.fake.called(), [made]);
        // It gets its brief once it runs, and as often as it takes: a send that fails loses nothing.
        *w.fake.deaf.lock().unwrap() = true;
        assert_eq!(w.looks(), ["unheard s-new"]);
        assert!(w.unit(&unit).is_parked());
        w.look();
        assert_eq!(w.fake.called(), ["unheard s-new"]);
        *w.fake.deaf.lock().unwrap() = false;
        w.look();
        let calls = w.fake.called();
        assert!(calls[0].starts_with("prompt s-new: "), "{calls:?}");
        for part in ["do the thing", "first this", "read_inbox"] {
            assert!(calls[0].contains(part), "{part}: {}", calls[0]);
        }
        let u = w.unit(&unit);
        assert_eq!(u.session_id.as_deref(), Some("s-new"));
        assert_eq!(u.parking, Default::default());
        let typed = answer_question::by_coordinator(&w.env(), C, "coordinator", "q1", "left");
        typed.unwrap();
        let inbox = w.inbox(&unit, "s-new");
        assert_eq!(inbox["events"][0]["type"], "returned", "{inbox}");
        assert_eq!(inbox["answers"][0]["body"], "left", "{inbox}");
    });
}

#[test]
fn a_new_session_whose_answer_was_lost_is_taken_and_no_other_one() {
    each(|mut w| {
        let (task, unit, session, monitor) = w.parked();
        w.read(&monitor, "h1", Ci::Failing);
        // The user has a session and a terminal of their own in the worktree.
        w.fake.place("s-user", &task_branch(&task));
        w.fake.place("s-shell", &task_branch(&task));
        w.give_up();
        w.fake.called();
        *w.fake.cut.lock().unwrap() = true;
        w.look();
        assert_eq!(w.fake.called().len(), 1, "one is made");
        assert_eq!(w.unit(&unit).session_id, Some(session.clone()));
        // A terminal opened meanwhile is no worker.
        w.fake.place("s-later", &task_branch(&task));
        {
            let mut snapshot = w.fake.snapshot.lock().unwrap();
            for s in &mut snapshot.sessions {
                if ["s-shell", "s-later"].contains(&s.id.as_str()) {
                    s.kind = SessionKind::Terminal;
                }
            }
            // The one that was made is not the first in the list.
            let made = snapshot.sessions.iter().position(|s| s.id == "s-new");
            let made = snapshot.sessions.remove(made.unwrap());
            snapshot.sessions.push(made);
        }
        w.now += 60;
        w.look();
        assert_eq!(w.fake.called(), Vec::<String>::new(), "no second one");
        assert_eq!(w.unit(&unit).session_id.as_deref(), Some("s-new"));
        assert!(w.looks()[0].starts_with("prompt s-new: "));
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
        assert_eq!(typed[0].session.as_deref(), Some("s-new"));
        let inbox = w.inbox(&unit, "s-new");
        assert_eq!(inbox["answers"][0]["body"], "right", "{inbox}");
    });
}

#[test]
fn a_new_session_whose_answer_was_lost_and_is_not_listed_yet_is_waited_for() {
    each(|mut w| {
        let (task, unit, session, monitor) = w.parked();
        w.read(&monitor, "h1", Ci::Failing);
        w.give_up();
        w.fake.called();
        *w.fake.cut.lock().unwrap() = true;
        w.look();
        assert_eq!(w.fake.called().len(), 1, "one is made");
        // Its daemon does not list it yet.
        let hidden = {
            let mut snapshot = w.fake.snapshot.lock().unwrap();
            let at = snapshot.sessions.iter().position(|s| s.id == "s-new");
            snapshot.sessions.remove(at.unwrap())
        };
        for _ in 0..2 {
            w.now += 60;
            w.look();
        }
        assert_eq!(w.fake.called(), Vec::<String>::new(), "no second one");
        assert_eq!(w.unit(&unit).session_id, Some(session));
        w.fake.snapshot.lock().unwrap().sessions.push(hidden);
        w.now += 60;
        w.look();
        assert_eq!(w.fake.called(), Vec::<String>::new(), "no second one");
        assert_eq!(w.unit(&unit).session_id.as_deref(), Some("s-new"));
        let _ = task;
    });
}

#[test]
fn a_resumed_session_that_dies_while_it_starts_was_never_back() {
    each(|mut w| {
        let (_, unit, session, monitor) = w.parked();
        w.read(&monitor, "h1", Ci::Failing);
        for failures in 1..=3 {
            w.look();
            assert_eq!(w.fake.called(), [format!("restart {session}")]);
            // It starts and the daemon tries again, which looks quiet.
            w.fake.process(&session, ProcessState::Starting);
            assert_eq!(w.looks(), Vec::<String>::new());
            // It is up for a moment.
            w.fake.process(&session, ProcessState::Up);
            assert_eq!(w.look().len(), 0);
            w.fake.process(&session, ProcessState::Starting);
            w.look();
            assert!(w.unit(&unit).is_parked(), "{failures}");
            w.fake.process(&session, ProcessState::Up);
            w.fake.state(&session, SessionState::Error);
            w.now += 60;
        }
        w.look();
        let calls = w.fake.called();
        assert!(calls[0].starts_with("create "), "{calls:?}");
    });
}

#[test]
fn a_session_no_process_runs_is_parked_without_a_stop() {
    each(|w| {
        let (task, unit) = w.implementing();
        w.report(&unit);
        // Its daemon restarted: the row looks quiet and nothing runs.
        w.fake.process(&format!("s-{task}"), ProcessState::Down);
        w.look();
        assert!(w.unit(&unit).is_parked());
        assert_eq!(w.fake.called(), Vec::<String>::new());
    });
}

#[test]
fn a_mark_for_a_lost_workspace_survives_a_restart_of_the_orchestrator() {
    each(|mut w| {
        let (task, _, _, _) = w.parked();
        w.fake.snapshot.lock().unwrap().locations[0].status = LocationStatus::Missing;
        w.look();
        w.look();
        assert_eq!(w.told_blocked(), 1);
        w.looks = Looks::default();
        w.now += 10;
        w.look();
        assert_eq!(w.blocks(&task), [BlockCause::WorkspaceLost].into());
        w.look();
        assert_eq!(w.told_blocked(), 1, "told once");
    });
}

#[test]
fn a_daemon_that_listed_no_project_yet_has_lost_no_workspace() {
    each(|w| {
        let (task, _, _, _) = w.parked();
        let listed = w.fake.snapshot.lock().unwrap().clone();
        let forget = || {
            let mut snapshot = w.fake.snapshot.lock().unwrap();
            snapshot.projects.clear();
            snapshot.locations.clear();
            snapshot.sessions.clear();
        };
        forget();
        w.look();
        w.look();
        assert!(w.blocks(&task).is_empty(), "nothing is known of it");
        // It lists the project without the worktree: that one is gone.
        *w.fake.snapshot.lock().unwrap() = listed.clone();
        w.fake.snapshot.lock().unwrap().locations.clear();
        w.fake.snapshot.lock().unwrap().sessions.clear();
        w.look();
        w.look();
        assert_eq!(w.blocks(&task), [BlockCause::WorkspaceLost].into());
        // Nothing is known again: the mark stays.
        forget();
        w.look();
        assert_eq!(w.blocks(&task), [BlockCause::WorkspaceLost].into());
        *w.fake.snapshot.lock().unwrap() = listed;
        w.look();
        assert!(w.blocks(&task).is_empty());
    });
}

#[test]
fn a_worker_the_user_starts_again_takes_the_mark_away() {
    each(|w| {
        for (state, down) in [
            (UnitState::Stopped, SessionState::Stopped),
            (UnitState::Failed, SessionState::Error),
        ] {
            let (task, unit) = w.implementing();
            let session = format!("s-{task}");
            w.units.set_state(&UnitId::new(&unit), state).unwrap();
            advance(&w.env(), &Projects::default()).unwrap();
            assert_eq!(w.blocks(&task).len(), 1);
            if state == UnitState::Failed {
                // Failed for its silence, and never down: that is no new start.
                w.look();
                w.look();
                assert_eq!(w.unit(&unit).record.state, state);
            }
            w.fake.state(&session, down);
            w.look();
            assert_eq!(w.unit(&unit).record.state, state);
            w.fake.state(&session, SessionState::Idle);
            w.look();
            assert_eq!(w.unit(&unit).record.state, state, "one look");
            let typed = w.look();
            assert_eq!(w.unit(&unit).record.state, UnitState::Running);
            assert!(w.blocks(&task).is_empty(), "{state:?}");
            assert!(typed.is_empty());
            let sent = w.fake.called();
            let told = |c: &String| c.starts_with(&format!("prompt {session}:"));
            assert_eq!(sent.iter().filter(|c| told(c)).count(), 1, "{sent:?}");
            assert_eq!(w.up.lock().unwrap().last(), Some(&unit));
            w.units
                .set_state(&UnitId::new(&unit), UnitState::Done)
                .unwrap();
            advance(&w.env(), &Projects::default()).unwrap();
        }
    });
}

#[test]
fn a_failed_worker_seen_down_is_revived_after_a_restart_of_the_orchestrator() {
    each(|mut w| {
        let (task, unit) = w.implementing();
        let session = format!("s-{task}");
        w.units
            .set_state(&UnitId::new(&unit), UnitState::Failed)
            .unwrap();
        advance(&w.env(), &Projects::default()).unwrap();
        w.fake.state(&session, SessionState::Error);
        w.look();
        // The orchestrator restarts: what its looks saw is gone, the store keeps the sight.
        w.looks = Looks::default();
        w.fake.state(&session, SessionState::Idle);
        w.look();
        w.look();
        w.look();
        assert_eq!(w.unit(&unit).record.state, UnitState::Running);
    });
}

#[test]
fn a_failed_worker_never_seen_down_stays_failed_after_a_restart_of_the_orchestrator() {
    each(|mut w| {
        let (task, unit) = w.implementing();
        let _ = &task;
        w.units
            .set_state(&UnitId::new(&unit), UnitState::Failed)
            .unwrap();
        advance(&w.env(), &Projects::default()).unwrap();
        for _ in 0..3 {
            w.look();
            w.looks = Looks::default();
        }
        assert_eq!(w.unit(&unit).record.state, UnitState::Failed);
    });
}

/// A session that is being started again may still be listed with how its last process ended: it
/// has not stopped (#3095).
#[test]
fn a_session_that_is_starting_is_no_exit() {
    each(|w| {
        let (task, _) = w.implementing();
        let session = format!("s-{task}");
        w.fake.state(&session, SessionState::Stopped);
        w.fake.process(&session, ProcessState::Starting);
        let snapshot = w.runtime.block_on(w.fake.list());
        assert!(stopped_sessions(&snapshot).is_empty());
    });
}

/// One listing may catch a session between two processes: only one that two looks in a row show
/// stopped has stopped (#3095).
#[test]
fn a_session_has_stopped_only_when_two_looks_in_a_row_show_it() {
    let listed = || vec!["s".to_owned()];
    let mut watch = LostWatch::default();
    assert!(watch.stopped(listed()).is_empty(), "one look");
    assert!(watch.stopped(Vec::new()).is_empty(), "it runs again");
    assert!(watch.stopped(listed()).is_empty(), "one look again");
    assert_eq!(watch.stopped(listed()), listed());
}

/// The coordinator that was told a worker does not go on hears when it does, once (#3095).
#[test]
fn the_coordinator_is_told_that_a_stopped_worker_runs_again() {
    each(|w| {
        let (task, unit) = w.implementing();
        let session = format!("s-{task}");
        w.units
            .set_state(&UnitId::new(&unit), UnitState::Stopped)
            .unwrap();
        advance(&w.env(), &Projects::default()).unwrap();
        assert_eq!(w.blocks(&task), [BlockCause::WorkerStopped].into());
        let unblocked = || {
            let all = w.messages.list(C).unwrap();
            all.into_iter()
                .filter(|(m, _)| m.message.event_type.as_deref() == Some("item_unblocked"))
                .map(|(m, _)| serde_json::from_str::<Value>(&m.message.body).unwrap())
                .collect::<Vec<_>>()
        };
        w.fake.state(&session, SessionState::Idle);
        w.look();
        assert!(unblocked().is_empty(), "one look");
        w.look();
        assert!(w.blocks(&task).is_empty());
        let told = unblocked();
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["cause"], "worker_stopped", "{told:?}");
        assert_eq!(told[0]["task"]["id"], task.as_str(), "{told:?}");
        w.look();
        w.look();
        assert_eq!(unblocked().len(), 1, "once");
    });
}

#[test]
fn a_returned_worker_that_exits_is_marked_although_it_reported_done_before() {
    each(|w| {
        let (task, unit) = w.implementing();
        let session = format!("s-{task}");
        let caller = Caller::Worker {
            unit: Box::new(w.unit(&unit)),
            session: session.clone(),
        };
        let done = json!({"outcome": "succeeded", "prs": [{"number": 12}]});
        serve_message(&w.env(), &caller, "report_done", &done.to_string()).unwrap();
        let monitor = w.report(&unit);
        let needed = || needed_units(&w.env()).unwrap();
        assert!(needed().is_empty(), "in CI it may exit");
        w.look();
        w.look();
        w.read(&monitor, "h1", Ci::Failing);
        w.look();
        w.fake.called();
        w.looks();
        assert_eq!(needed(), [unit.clone()].into());
        w.fake.state(&session, SessionState::Stopped);
        let settled = settle_exited(&w.message_env(), &[session], &needed()).unwrap();
        assert_eq!(settled, [unit.as_str()]);
        advance(&w.env(), &Projects::default()).unwrap();
        assert_eq!(w.blocks(&task), [BlockCause::WorkerStopped].into());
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
        assert_eq!(w.fake.called(), [format!("restart {session}")]);
        *w.fake.deaf.lock().unwrap() = true;
        assert_eq!(w.looks(), [format!("unheard {session}")]);
        assert!(w.unit(&unit).is_parked(), "it was told nothing");
        *w.fake.deaf.lock().unwrap() = false;
        w.look();
        let typed = w.fake.called();
        assert_eq!(typed.len(), 1, "nothing to read: it is told to go on");
        assert!(typed[0].contains("IMPLEMENT"), "{typed:?}");
        assert!(!w.unit(&unit).is_parked());
        assert_eq!(UnitId::new(unit.clone()).as_str(), unit);
    });
}

// Tasks on hold (#2956 research R6).

impl World {
    fn hold(&self, task: &str) {
        let jaro = OrderedBy::User {
            user: "u1".into(),
            name: "jaro".into(),
        };
        self.change(|b| assert!(b.hold(task, &jaro, None, self.now)));
    }

    fn resume(&self, task: &str) {
        self.change(|b| assert!(b.resume(task, self.now)));
    }

    /// `d1` was seen to take so many `workers`, with so many `live` ones.
    fn saw(&self, workers: u64, live: u64) {
        let facts = DaemonFacts {
            memory: None,
            live_workers: live,
            live_coordinators: 0,
            worker_cap: Some(workers),
            memory_floor_mib: None,
            load_limit: 1.0,
            load1: None,
            cores: 1,
            git_author: false,
            measured: Default::default(),
            worker: Default::default(),
        };
        let machine = Machine {
            facts: Some(facts),
            held: 0,
        };
        self.queue.saw(Look {
            machines: [("d1".to_owned(), machine)].into(),
            ..Look::default()
        });
    }

    /// What the board makes of it.
    fn machine(&self) -> PoolRoom {
        let mut rooms = None;
        self.change(|b| rooms = b.board.rooms.clone());
        rooms.unwrap().pools[&Pool::Machine("d1".to_owned())].clone()
    }

    /// The board's part of a tick, just after `d1` was seen to take so many `workers`.
    fn tick(&self, workers: u64) {
        self.saw(workers, 0);
        let projects = Projects {
            fresh: true,
            ..Projects::default()
        };
        advance(&self.env(), &projects).unwrap();
    }

    fn slot(&self, task: &str) -> Slot {
        match self.queue.get(task).unwrap().unwrap().place {
            ItemState::Open(open) => open.slot,
            ItemState::Ended(_) => panic!("{task} is over"),
        }
    }

    fn stopping(&self, task: &str) -> bool {
        let units = self.units.units().unwrap();
        let unit = self.queue.get(task).unwrap().unwrap().unit;
        let worker = units
            .iter()
            .find(|u| unit.as_deref() == Some(u.record.id.as_str()));
        let board = self.queue.board(&units).unwrap();
        let unparked = |u: &StoredUnit| u.record.state == UnitState::Running && !u.is_parked();
        worker.is_some_and(unparked) || board.unstopped.contains(task)
    }
}

#[test]
fn a_held_worker_is_parked_and_stopped_in_the_middle_of_its_turn_and_goes_on_once_after_the_resume()
{
    each(|w| {
        let (task, unit) = w.implementing();
        let session = format!("s-{task}");
        w.fake.state(&session, SessionState::Working);
        w.hold(&task);
        assert!(w.stopping(&task));
        // An exit that is seen before the stop is answered counts as none.
        let (store, id) = (
            SqlUnitStore::new(w.db.clone(), TenantId::default()),
            unit.clone(),
        );
        *w.fake.at_stop.lock().unwrap() = Some(Box::new(move || {
            let units = store.units().unwrap();
            let unit = units.iter().find(|u| u.record.id.as_str() == id).unwrap();
            assert!(unit.is_parked(), "parked before it is stopped");
        }));
        w.look();
        assert_eq!(w.fake.called(), [format!("stop {session}")]);
        w.look();
        assert!(!w.stopping(&task));
        let note = w.queue.get(&task).unwrap().unwrap().hold_note.unwrap();
        assert!(note.cut_off, "{note:?}");
        w.tick(1);
        w.look();
        assert!(w.fake.called().is_empty(), "a held worker stays away");

        w.resume(&task);
        assert_eq!(w.slot(&task), Slot::AfterHold { since: 1_000 });
        w.look();
        assert!(w.fake.called().is_empty(), "no room was given yet");
        w.tick(1);
        assert_eq!(w.slot(&task), Slot::Taken);
        w.look();
        assert_eq!(w.fake.called(), [format!("restart {session}")]);
        let typed = w.looks();
        assert_eq!(typed.len(), 1, "{typed:?}");
        assert!(!w.unit(&unit).is_parked());
        w.look();
        assert!(w.fake.called().is_empty(), "one session runs");
    });
}

/// FR-012: a worker that was cut off is still told so when its task is held again before the resume
/// reached it.
#[test]
fn a_hold_given_again_before_the_worker_was_told_keeps_that_it_was_cut_off() {
    each(|w| {
        let (task, _) = w.implementing();
        w.fake.state(&format!("s-{task}"), SessionState::Working);
        w.hold(&task);
        w.look();
        w.look();
        let note = || w.queue.get(&task).unwrap().unwrap().hold_note.unwrap();
        assert!(note().cut_off, "{:?}", note());
        w.resume(&task);
        w.hold(&task);
        w.resume(&task);
        let note = note();
        assert!(note.cut_off && note.told.is_none(), "{note:?}");
    });
}

/// FR-031: on a shared machine the start of a held task still ends in a worker, which reads its brief
/// after the resume.
#[test]
fn a_task_held_while_its_worker_starts_gets_its_brief_after_the_resume() {
    each(|w| {
        let (task, unit) = w.starting();
        w.hold(&task);
        w.link(&task, &unit);
        assert!(w.unit(&unit).parking.brief_due);
        let session = format!("s-{task}");
        w.look();
        assert_eq!(w.fake.called(), [format!("stop {session}")]);
        w.look();
        w.resume(&task);
        w.tick(1);
        w.look();
        assert_eq!(w.fake.called(), [format!("restart {session}")]);
        let typed = w.looks();
        let briefs = typed.iter().filter(|t| t.contains("do the thing"));
        assert_eq!(briefs.count(), 1, "{typed:?}");
        assert!(!w.unit(&unit).parking.brief_due);
        assert!(w.looks().is_empty());
    });
}

/// FR-005, FR-011: the same for a task that was resumed before its worker was there: it has no slot yet, so
/// its worker does not run, and reads its brief once it has one.
#[test]
fn a_task_resumed_while_its_worker_starts_gets_its_brief_once_it_has_room() {
    each(|w| {
        let (task, unit) = w.starting();
        w.hold(&task);
        w.resume(&task);
        w.link(&task, &unit);
        assert!(w.unit(&unit).parking.brief_due);
        let session = format!("s-{task}");
        w.fake.state(&session, SessionState::Working);
        w.look();
        assert_eq!(w.fake.called(), [format!("stop {session}")]);
        w.look();
        assert!(w.fake.called().is_empty(), "it waits for room");
        assert_eq!(w.slot(&task), Slot::AfterHold { since: 1_000 });
        w.tick(1);
        w.look();
        assert_eq!(w.fake.called(), [format!("restart {session}")]);
        let typed = w.looks();
        let briefs = typed.iter().filter(|t| t.contains("do the thing"));
        assert_eq!(briefs.count(), 1, "{typed:?}");
        assert!(!w.unit(&unit).parking.brief_due);
        assert!(w.looks().is_empty());
    });
}

/// The same when it got its room before a look could stop it: the live worker reads its brief, once.
#[test]
fn a_worker_that_was_never_stopped_reads_the_brief_that_is_due() {
    each(|w| {
        let (task, unit) = w.starting();
        w.hold(&task);
        w.link(&task, &unit);
        w.resume(&task);
        w.tick(1);
        assert_eq!(w.slot(&task), Slot::Taken);
        w.look();
        assert!(w.fake.called().is_empty());
        let typed = w.looks();
        let briefs = typed.iter().filter(|t| t.contains("do the thing"));
        assert_eq!(briefs.count(), 1, "{typed:?}");
        let parking = w.unit(&unit).parking;
        assert!(!parking.brief_due && parking.at.is_none(), "{parking:?}");
        assert!(w.looks().is_empty());
    });
}

#[test]
fn a_held_worker_that_is_not_stopped_is_stopped_by_a_later_look() {
    each(|w| {
        let (task, _) = w.implementing();
        let session = format!("s-{task}");
        w.hold(&task);
        let answers = |status| w.fake.snapshot.lock().unwrap().daemons[0].status = status;
        answers(DaemonStatus::Offline);
        w.look();
        assert!(w.fake.called().is_empty());
        assert!(w.stopping(&task), "its daemon does not answer");
        answers(DaemonStatus::Online);
        *w.fake.stuck.lock().unwrap() = true;
        w.look();
        w.look();
        assert_eq!(w.fake.called(), vec![format!("stop {session}"); 2]);
        assert!(w.stopping(&task));
        *w.fake.stuck.lock().unwrap() = false;
        w.look();
        w.look();
        assert_eq!(w.fake.called(), [format!("stop {session}")]);
        assert!(!w.stopping(&task));
    });
}

/// A worker marked failed for its silence may still run, and one that was stopped may be started
/// again: neither does while its task is on hold, and the unit keeps its state.
#[test]
fn a_failed_or_stopped_worker_of_a_held_task_does_not_run() {
    for state in [UnitState::Failed, UnitState::Stopped] {
        each(|w| {
            let (task, unit) = w.implementing();
            let session = format!("s-{task}");
            let id = w.unit(&unit).record.id;
            w.units.set_state(&id, state).unwrap();
            advance(&w.env(), &Projects::default()).unwrap();
            w.hold(&task);
            w.look();
            assert_eq!(w.fake.called(), [format!("stop {session}")]);
            w.look();
            assert!(!w.stopping(&task));
            w.fake.state(&session, SessionState::Idle);
            w.look();
            w.look();
            assert_eq!(w.fake.called(), [format!("stop {session}")]);
            assert_eq!(w.unit(&unit).record.state, state);

            w.resume(&task);
            w.look();
            assert!(w.fake.called().is_empty());
            w.tick(1);
            w.look();
            assert_eq!(w.fake.called(), [format!("restart {session}")]);
            w.looks();
            assert_eq!(w.unit(&unit).record.state, UnitState::Running);
            assert_eq!(w.blocks(&task), BTreeSet::new());
        });
    }
}

#[test]
fn a_resumed_task_whose_place_was_taken_after_the_look_frees_its_slot_again() {
    each(|mut w| {
        let (task, _) = w.implementing();
        w.hold(&task);
        w.look();
        w.look();
        w.fake.called();
        w.resume(&task);
        w.tick(1);
        assert_eq!(w.slot(&task), Slot::Taken);
        w.room = false;
        w.now += 1;
        w.look();
        assert!(w.fake.called().is_empty());
        assert_eq!(w.slot(&task), Slot::AfterHold { since: 1_000 });
        assert_eq!(
            w.waiting(&task),
            serde_json::to_value(WaitCause::Machine).unwrap()
        );
        w.tick(0);
        assert_eq!(w.slot(&task), Slot::AfterHold { since: 1_000 });
        w.room = true;
        w.tick(1);
        w.look();
        assert_eq!(w.fake.called(), [format!("restart s-{task}")]);
    });
}

/// FR-011: a resumed worker on its way back holds its place, until its machine turns out to be full: then
/// its task asks for room again and holds none.
#[test]
fn a_resumed_task_whose_machine_was_full_asks_for_room_again_and_holds_no_place() {
    each(|w| {
        let (task, _) = w.implementing();
        w.hold(&task);
        w.look();
        w.look();
        w.resume(&task);
        w.tick(1);
        assert_eq!(w.slot(&task), Slot::Taken);
        let d1 = Pool::Machine("d1".to_owned());
        let board = || w.queue.board(&w.units.units().unwrap()).unwrap().board;
        let on_its_way = board().rooms.unwrap();
        assert_eq!(on_its_way.needs[&task], HostNeed::Has);
        assert_eq!(on_its_way.pools[&d1].holders, [task.clone()].into());
        assert_eq!(on_its_way.pools[&d1].free, 0);
        assert!(w.queue.set_machine_wait(&task, true).unwrap());
        let rooms = board().rooms.unwrap();
        assert_eq!(rooms.needs[&task], HostNeed::OneOf([d1.clone()].into()));
        assert!(rooms.pools[&d1].holders.is_empty(), "{rooms:?}");
        assert_eq!(rooms.pools[&d1].free, 1);
    });
}

/// FR-018: the session of a unit that is over gives its place back for a moment only, and one that no task
/// has is stopped by nobody, so no first task waits for either for ever.
#[test]
fn a_unit_that_is_over_is_not_leaving_for_ever() {
    for kind in [DecisionKind::Approve, DecisionKind::RejectTodo] {
        each(|mut w| {
            let alone = NewUnit::new("a", "alone", "d1")
                .unwrap()
                .for_coordinator(CoordinatorId::new(C))
                .with_session("s-alone");
            let alone = w.units.start_unit(alone).unwrap().record.id;
            w.units.set_state(&alone, UnitState::Done).unwrap();
            w.saw(1, 1);
            assert_eq!(w.machine().leaving, 0, "no board stops it");
            let (unit, session) = w.decided(kind);
            assert_eq!(w.machine().leaving, 1, "its last turn runs");
            w.look();
            w.look();
            assert_eq!(w.fake.called(), [format!("stop {session}")]);
            assert!(w.unit(&unit).is_parked());
            assert_eq!(w.machine().leaving, 1);
            w.now += 31;
            let room = w.machine();
            assert_eq!(room.leaving, 0);
            assert_eq!(room.outside, [Outside::UserSessions].into());
        });
    }
}

/// FR-010: a held task that ends does not bring its dead worker back.
#[test]
fn a_held_task_that_ends_leaves_its_dead_worker_alone() {
    each(|w| {
        let (task, unit) = w.implementing();
        let monitor = w.report(&unit);
        let id = w.unit(&unit).record.id;
        w.units.set_state(&id, UnitState::Failed).unwrap();
        w.hold(&task);
        w.read_as(&monitor, PrState::Merged, "h1", Ci::Passing);
        assert!(!w.queue.get(&task).unwrap().unwrap().is_open());
        let unit = w.unit(&unit);
        assert_eq!(unit.record.state, UnitState::Failed);
        assert!(!unit.is_parked());
    });
}

/// FR-012: a new attempt has a new worker, which was never on hold.
#[test]
fn a_task_sent_back_to_todo_forgets_the_hold_of_its_last_worker() {
    each(|w| {
        let (task, unit) = w.implementing();
        w.hold(&task);
        w.resume(&task);
        w.tick(1);
        assert!(w.queue.get(&task).unwrap().unwrap().hold_note.is_some());
        w.decide(&task, &unit, DecisionKind::RejectTodo);
        let stored = w.queue.get(&task).unwrap().unwrap();
        assert_eq!((stored.phase_text(), stored.unit), ("todo", None));
        assert_eq!(stored.hold_note, None);
    });
}

/// SC-010, FR-013: a return whose machine was full keeps its slot, and a task that waits after a hold
/// gets no place before it.
#[test]
fn a_return_without_room_goes_before_a_resumed_task() {
    each(|mut w| {
        let (back, _, session, monitor) = w.parked();
        let (task, _) = w.implementing();
        w.hold(&task);
        w.look();
        w.look();
        w.fake.called();
        w.resume(&task);
        w.read(&monitor, "h1", Ci::Failing);
        w.room = false;
        w.look();
        assert_eq!(w.slot(&back), Slot::Taken);
        assert!(w.queue.get(&back).unwrap().unwrap().machine_wait);
        w.room = true;
        w.tick(1);
        assert_eq!(w.slot(&back), Slot::Taken);
        assert_eq!(w.slot(&task), Slot::AfterHold { since: 1_000 });
        w.look();
        assert_eq!(w.fake.called(), [format!("restart {session}")]);
    });
}

fn refusal(w: &World, named: Named<'_>) -> Option<(String, String)> {
    let refused = guard(&w.queue, &w.units, named).err();
    refused.map(|e| (e.code, e.message))
}

/// FR-005, FR-014: nobody starts the worker of a held task, or puts input into it, and the refusal of one
/// that waits says for what.
#[test]
fn a_held_worker_is_not_started_by_hand() {
    each(|w| {
        let (task, unit) = w.implementing();
        let session = format!("s-{task}");
        let names = [Named::Session(&session), Named::Unit(&unit)];
        let codes = |w: &World| names.map(|n| refusal(w, n).map(|(code, _)| code));
        assert_eq!(codes(&w), [None, None]);
        w.hold(&task);
        assert_eq!(codes(&w), [Some("on_hold".into()), Some("on_hold".into())]);
        assert_eq!(refusal(&w, Named::Session("s-other")), None);
        // Nor by drafts that are typed into the session of its location.
        let snapshot = w.fake.snapshot.lock().unwrap().clone();
        let at = |id: &str| {
            let units = w.units.units().unwrap();
            let there = units_at(&snapshot, &units, id);
            there
                .map(|u| u.record.id.as_str().to_owned())
                .collect::<Vec<_>>()
        };
        let mine = snapshot.sessions.iter().find(|s| s.id == session).unwrap();
        assert_eq!(at(&mine.location_id), vec![unit.clone()]);
        assert_eq!(at("l-other"), [""; 0]);
        w.look();
        w.look();
        w.resume(&task);
        let (code, message) = refusal(&w, names[0]).unwrap();
        assert_eq!(code, "waits_for_room");
        assert!(message.contains("room on its machine"), "{message}");
        w.tick(1);
        assert_eq!(codes(&w), [None, None]);
        // Rows that cannot be read are no permission.
        let sql = "ALTER TABLE queue_tasks RENAME TO gone";
        text_rows(&w.db, sql);
        assert_eq!(refusal(&w, names[0]).unwrap().0, "internal");
    });
}

#[test]
fn every_request_that_wakes_a_worker_names_it() {
    let request = |value: Value| serde_json::from_value::<RequestBody>(value).unwrap();
    let guarded = [
        json!({"type": "send_prompt", "daemon": "d1", "session": "s", "text": "go", "images": []}),
        json!({"type": "send_now", "daemon": "d1", "session": "s", "entries": [1]}),
        json!({"type": "interrupt_and_send", "daemon": "d1", "session": "s", "turn": 7, "entry": 1}),
        json!({"type": "restart_session", "daemon": "d1", "session": "s"}),
        json!({"type": "open_terminal", "daemon": "d1", "session": "s"}),
        json!({"type": "terminal_input", "session": "s", "serial": 1, "data": "eA=="}),
        json!({"type": "answer_permission", "daemon": "d1", "session": "s", "prompt": 1,
            "choice": {"kind": "allow"}}),
    ];
    for value in guarded {
        let body = request(value.clone());
        assert_eq!(wakes(&body), Some(Named::Session("s")), "{value}");
    }
    let start = request(json!({"type": "start_worker_session", "unit": "u"}));
    assert_eq!(wakes(&start), Some(Named::Unit("u")));
    // Its drafts are typed into the session of the location.
    let review = request(
        json!({"type": "send_review", "daemon": "d1", "project": "d1:a",
        "location": "l"}),
    );
    assert_eq!(wakes(&review), Some(Named::Location("l")));
    for value in [
        json!({"type": "end_session", "daemon": "d1", "session": "s"}),
        json!({"type": "resume_task", "task": "t"}),
        json!({"type": "answer_question", "request_id": "r", "text": "yes"}),
    ] {
        assert_eq!(wakes(&request(value.clone())), None, "{value}");
    }
}

// What a worker is told once its task goes on (#2956 research R7).

impl World {
    /// The events of `kind` as (reader, body), oldest first.
    fn events(&self, kind: &str) -> Vec<(Option<String>, Value)> {
        let all = self.messages.list(C).unwrap().into_iter();
        all.filter(|(m, _)| m.message.event_type.as_deref() == Some(kind))
            .map(|(m, _)| {
                let body = serde_json::from_str(&m.message.body).unwrap();
                (m.message.to_session, body)
            })
            .collect()
    }

    /// Holds `task` and lets its worker stop.
    fn hold_and_stop(&self, task: &str) {
        self.hold(task);
        self.look();
        self.look();
        self.fake.called();
    }

    /// Resumes `task`, gives it room and lets its session come back; what was typed.
    fn go_on(&self, task: &str) -> Vec<String> {
        self.resume(task);
        self.tick(1);
        self.look();
        let session = self.unit(&self.queue.get(task).unwrap().unwrap().unit.unwrap());
        let session = session.session_id.unwrap();
        assert_eq!(self.fake.called(), [format!("restart {session}")]);
        self.looks()
    }

    /// As at the next boot: what may be untold is told again.
    fn tell_again(&self) {
        self.outbox.missed();
        tell_missed(&self.env());
    }
}

/// #3072 FR-009: a conflict of a task that is on hold in IMPLEMENT is named once, by the message of the
/// resume.
#[test]
fn a_conflict_during_a_hold_is_named_by_the_resume_alone() {
    each(|mut w| {
        let (task, unit) = w.implementing();
        let made = w.prs.register(C, "a", "repo", 12, Some(&unit), w.now);
        let Registered::Monitor(m) = made.unwrap() else {
            panic!("watched elsewhere");
        };
        // Later than its plan, which is no news of the hold.
        w.now += 10;
        w.hold_and_stop(&task);
        w.now += 10;
        let read = PrRead::Read {
            state: PrState::Open,
            ci: Ci::Pending,
            failing_checks: vec![],
            review: Review::None,
            head: Some("h1".to_owned()),
            branch: None,
            url: None,
            details: Box::new(PrDetails {
                mergeable: Mergeable::Conflicting,
                base: Some("main".to_owned()),
                ..PrDetails::default()
            }),
        };
        let env = PrEnv {
            prs: &w.prs,
            messages: &w.messages,
            units: &w.units,
            now: w.now,
            facts: &micold_orchestrator::coordination::operations::judge_report::NoFacts,
        };
        apply_read(&env, &m, &read).unwrap();
        advance(&w.env(), &Projects::default()).unwrap();
        assert_eq!(w.events("returned"), []);
        w.now += 10;
        assert_eq!(w.go_on(&task).len(), 1);
        advance(&w.env(), &Projects::default()).unwrap();
        w.tell_again();
        assert_eq!(w.events("returned"), []);
        let told = w.events("resumed");
        assert_eq!(told.len(), 1, "{told:?}");
        let body = &told[0].1;
        assert_eq!(body["cause"], "conflict");
        assert_eq!(body["prs"][0]["base"], "main");
        let next = body["next"].as_str().unwrap();
        assert!(
            next.contains("merge origin/main into your branch (no rebase, no force push)"),
            "{next}"
        );
    });
}

/// FR-007, FR-012: what happens to a held task is told to nobody while it is on hold, and its worker
/// reads it once, in one message.
#[test]
fn a_failure_during_a_hold_is_told_once_and_to_the_worker_after_the_resume() {
    each(|mut w| {
        let (task, _, session, monitor) = w.parked();
        w.hold(&task);
        w.now += 10;
        w.read(&monitor, "h1", Ci::Failing);
        w.tell_again();
        for kind in ["ci_failed", "returned", "item_blocked", "resumed"] {
            assert_eq!(w.events(kind), [], "{kind}");
        }
        // The board has the news all the same.
        let seen = w.prs.get(&monitor).unwrap().unwrap().record;
        assert_eq!(seen.ci, Ci::Failing);
        let item = w.queue.get(&task).unwrap().unwrap();
        assert_eq!((item.phase_text(), item.bounces), ("ci", 0));

        w.look();
        w.look();
        w.fake.called();
        w.now += 10;
        let typed = w.go_on(&task);
        assert_eq!(typed.len(), 1, "{typed:?}");
        assert!(typed[0].contains("read_inbox"), "{typed:?}");
        let told = w.events("resumed");
        assert_eq!(told.len(), 1);
        let (reader, body) = &told[0];
        assert_eq!(reader.as_deref(), Some(&*session));
        assert_eq!(body["cause"], "checks_failed");
        assert_eq!(body["phase"], "implement");
        assert_eq!(body["bounces"], 1);
        assert_eq!(body["cut_off"], false);
        let held = json!({"since": 1_000, "until": 1_020, "by": "user"});
        assert_eq!(body["held"], held);
        assert_eq!(body["prs"][0]["head"], "h1");
        w.tell_again();
        w.look();
        assert_eq!(w.events("returned"), [], "it was told with the resume");
        assert_eq!(w.events("resumed").len(), 1);

        // A later return is one as any other, also when its machine is full.
        let unit = w.queue.get(&task).unwrap().unwrap().unit.unwrap();
        w.report(&unit);
        w.fake.state(&session, SessionState::Idle);
        w.look();
        w.look();
        w.fake.called();
        w.read(&monitor, "h2", Ci::Failing);
        // CI first, and back with the next look.
        advance(&w.env(), &Projects::default()).unwrap();
        assert_eq!(w.events("returned").len(), 1);
        w.room = false;
        w.look();
        assert_eq!(w.slot(&task), Slot::Taken);
        assert!(w.queue.get(&task).unwrap().unwrap().machine_wait);
    });
}

/// FR-007: whether a change is told of goes by the items of its own pull request, not by another
/// item's that runs beside it (#2900: the same filter leaves out the links that are only monitored).
#[test]
fn a_held_items_failure_stays_quiet_while_another_item_has_a_pull_request() {
    each(|mut w| {
        let (task, _, _, monitor) = w.parked();
        let (_, other) = w.implementing();
        w.prs
            .register(C, "a", "repo", 13, Some(&other), w.now)
            .unwrap();
        w.hold(&task);
        w.now += 10;
        w.read(&monitor, "h1", Ci::Failing);
        assert_eq!(w.events("ci_failed"), []);
    });
}

#[test]
fn a_worker_that_was_cut_off_is_told_so_once_per_hold() {
    each(|mut w| {
        let (task, _) = w.implementing();
        let session = format!("s-{task}");
        w.fake.state(&session, SessionState::Working);
        w.now += 5;
        w.hold_and_stop(&task);
        w.go_on(&task);
        let told = w.events("resumed");
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].1["cause"], "goes_on");
        assert_eq!(told[0].1["cut_off"], true);
        let next = told[0].1["next"].as_str().unwrap();
        assert!(next.contains("cut off"), "{next}");
    });
    each(|mut w| {
        let (task, _) = w.implementing();
        w.hold_and_stop(&task);
        w.go_on(&task);
        w.now += 5;
        w.hold_and_stop(&task);
        w.go_on(&task);
        let told = w.events("resumed");
        assert_eq!(told.len(), 2);
        let next = told[1].1["next"].as_str().unwrap();
        assert!(!next.contains("cut off"), "{next}");
    });
}

/// A hold that is taken away before its worker was stopped leaves the session as it is.
#[test]
fn a_worker_that_was_never_stopped_is_told_of_the_hold_too() {
    each(|w| {
        let (task, _) = w.implementing();
        w.hold(&task);
        w.resume(&task);
        w.tick(1);
        assert_eq!(w.slot(&task), Slot::Taken);
        let pointers = w.look();
        assert_eq!(w.fake.called(), Vec::<String>::new());
        assert_eq!(pointers.len(), 1, "{pointers:?}");
        assert_eq!(w.events("resumed").len(), 1);
        assert_eq!(w.look(), []);
        assert_eq!(w.events("resumed").len(), 1);
    });
}

/// FR-007: a newer green run takes the failure back, and the worker is not needed.
#[test]
fn green_checks_during_the_hold_replace_the_failure() {
    each(|mut w| {
        let (task, _, _, monitor) = w.parked();
        w.hold(&task);
        w.read(&monitor, "h1", Ci::Failing);
        w.now += 10;
        w.read(&monitor, "h1", Ci::Passing);
        w.resume(&task);
        w.tick(1);
        w.look();
        w.look();
        let item = w.queue.get(&task).unwrap().unwrap();
        assert_eq!((item.phase_text(), item.bounces), ("review_ship", 0));
        assert_eq!(w.events("resumed"), []);
        assert_eq!(w.fake.called(), Vec::<String>::new());
    });
}

/// US1.8: a conversation that cannot be resumed goes on in a new session, with the brief and the message.
#[test]
fn a_new_session_reads_what_the_held_one_was_to_be_told() {
    each(|mut w| {
        let (task, unit) = w.implementing();
        w.hold_and_stop(&task);
        w.resume(&task);
        w.tick(1);
        w.give_up();
        *w.fake.dead.lock().unwrap() = false;
        let mut typed = Vec::new();
        for _ in 0..6 {
            w.look();
            typed.extend(w.fake.called());
        }
        let session = w.unit(&unit).session_id.unwrap();
        assert_ne!(session, format!("s-{task}"));
        let brief = typed.iter().filter(|t| t.contains("do the thing"));
        assert_eq!(brief.count(), 1, "{typed:?}");
        let told = w.events("resumed");
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].0.as_deref(), Some(&*session));
    });
}

/// contracts/agent-tools.md *Changed*: a worker that still runs changes nothing of its held task.
#[test]
fn a_held_worker_reports_nothing() {
    each(|w| {
        let (task, unit) = w.implementing();
        assert!(worker_may_act(&w.queue, &unit).is_ok());
        w.hold(&task);
        assert_eq!(worker_may_act(&w.queue, &unit).unwrap_err().code, "on_hold");
        w.resume(&task);
        assert!(worker_may_act(&w.queue, &unit).is_ok());
    });
}

/// #2992 (FR-005): a session that replaces one runs on what that one was on, also on the CLI's own
/// default; where the replaced one is not known any more, on what a new worker would take.
#[test]
fn default_models_are_for_a_replacement_whose_session_is_not_known() {
    for (known, want) in [
        (
            Some((Some("opus"), Some("high"))),
            (Some("opus"), Some("high")),
        ),
        (Some((None, None)), (None, None)),
        (None, (Some("haiku"), None)),
    ] {
        each(|mut w| {
            let (_, _, session, monitor) = w.parked();
            w.read(&monitor, "h1", Ci::Failing);
            w.give_up();
            {
                let mut snapshot = w.fake.snapshot.lock().unwrap();
                match known {
                    None => snapshot.sessions.retain(|s| s.id != session),
                    Some((model, effort)) => {
                        let mut all = snapshot.sessions.iter_mut();
                        let old = all.find(|s| s.id == session).unwrap();
                        old.model = model.map(str::to_owned);
                        old.effort = effort.map(str::to_owned);
                    }
                }
            }
            w.look();
            let on = w.fake.on.lock().unwrap().clone();
            let want = (want.0.map(str::to_owned), want.1.map(str::to_owned));
            assert_eq!(on, [want], "{known:?}");
        });
    }
}

/// #2996 (FR-020): where the replaced session is not known any more, the new one runs on what the
/// worker in its own pod was started on, which are the values a user confirmed for the project then.
#[test]
fn a_replacement_in_a_pod_keeps_the_picks_of_its_worker() {
    for (model, effort) in [(Some("opus"), Some("high")), (None, None)] {
        each(|mut w| {
            let (task, unit, session, monitor) = w.parked();
            let picks = (model.map(str::to_owned), effort.map(str::to_owned));
            w.in_pod(
                &task,
                &unit,
                SessionPicks::stored(picks.0.clone(), picks.1.clone()),
            );
            w.read(&monitor, "h1", Ci::Failing);
            w.give_up();
            let gone = |s: &Session| s.id != session;
            w.fake.snapshot.lock().unwrap().sessions.retain(gone);
            w.look();
            assert_eq!(*w.fake.on.lock().unwrap(), [picks]);
        });
    }
}

// A dead worker that runs again (#2904).

impl World {
    /// The worker of `task` ends as `state`, is seen down, and its item gives its place up.
    fn die(&mut self, task: &str, unit: &str, state: UnitState) {
        self.fake.state(&format!("s-{task}"), SessionState::Stopped);
        self.give_place_up(task, unit, state);
    }

    /// The worker of `task` ends as `state`, whatever its session is, and its item gives its place up.
    fn give_place_up(&mut self, task: &str, unit: &str, state: UnitState) {
        self.units.set_state(&UnitId::new(unit), state).unwrap();
        advance(&self.env(), &Projects::default()).unwrap();
        self.look();
        self.fake.called();
        self.now += 900;
        advance(&self.env(), &Projects::default()).unwrap();
        assert_eq!(self.slot(task), Slot::Released);
        self.look();
        // The release leaves the session as it is (FR-007).
        let (calls, session) = (self.fake.called(), format!("s-{task}"));
        assert!(!calls.iter().any(|c| c.contains(&session)), "{calls:?}");
    }

    /// What `cause` says of the worker `unit` is so, or is over.
    fn there(&self, cause: BlockCause, unit: &str, there: bool) {
        if cause == BlockCause::WorkspaceLost {
            let status = [LocationStatus::Missing, LocationStatus::Clean][usize::from(there)];
            self.fake.snapshot.lock().unwrap().locations[0].status = status;
            return;
        }
        let state = ["unreachable", "running"][usize::from(there)];
        let sql = "UPDATE worker_pods SET state = $1, pod = 'present' WHERE unit_id = $2";
        let done = self.runtime.block_on(
            sqlx::query(sql)
                .bind(state)
                .bind(unit.to_owned())
                .execute(self.db.pool()),
        );
        assert_eq!(done.unwrap().rows_affected(), 1);
    }

    fn dead_since(&self, task: &str) -> Option<i64> {
        self.queue.get(task).unwrap().unwrap().dead_since
    }

    /// `n` looks; the calls about `session` that start with `kind`.
    fn after(&self, n: usize, kind: &str, session: &str) -> usize {
        for _ in 0..n {
            self.look();
        }
        let of = format!("{kind} {session}");
        let calls = self.fake.called();
        calls.iter().filter(|c| c.starts_with(&of)).count()
    }

    fn only_one_implements(&self) {
        let mut kanban = self.queue.kanban();
        kanban.limits.implement = 1;
        self.queue.set_kanban(kanban);
    }
}

#[test]
fn a_released_worker_that_runs_again_gets_its_place_back_and_is_told_once() {
    each(|mut w| {
        w.saw(5, 0);
        for state in [UnitState::Stopped, UnitState::Failed] {
            let (task, unit) = w.implementing();
            let session = format!("s-{task}");
            w.die(&task, &unit, state);
            w.fake.state(&session, SessionState::Idle);
            w.look();
            assert_eq!(w.slot(&task), Slot::Released, "one look");
            w.look();
            assert_eq!((w.slot(&task), w.dead_since(&task)), (Slot::Taken, None));
            assert!(w.blocks(&task).is_empty());
            for _ in 0..4 {
                w.look();
            }
            let calls = w.fake.called();
            let about = |kind: &str| format!("{kind} {session}");
            let of = |kind: &str| calls.iter().filter(|c| c.starts_with(&about(kind))).count();
            assert_eq!((of("prompt"), of("stop")), (1, 0), "{calls:?}");
            assert!(!w.unit(&unit).parking.go_on_due);
            w.units
                .set_state(&UnitId::new(&unit), UnitState::Done)
                .unwrap();
            advance(&w.env(), &Projects::default()).unwrap();
        }
    });
}

#[test]
fn a_released_worker_that_runs_again_without_room_is_parked_and_told_once_it_has_some() {
    each(|mut w| {
        w.saw(5, 0);
        w.only_one_implements();
        let (task, unit) = w.implementing();
        let session = format!("s-{task}");
        w.die(&task, &unit, UnitState::Stopped);
        let (_, other) = w.implementing();
        w.fake.state(&session, SessionState::Working);
        w.look();
        w.look();
        let since = w.now;
        assert_eq!(w.slot(&task), Slot::AfterHold { since });
        assert!(w.blocks(&task).is_empty());
        // In its turn it is let be, and it is not told to go on.
        assert_eq!(w.fake.called(), Vec::<String>::new());
        assert_eq!(w.after(2, "stop", &session), 0);
        w.fake.state(&session, SessionState::Idle);
        assert_eq!(w.after(3, "stop", &session), 1);
        assert!(w.unit(&unit).is_parked());
        assert!(w.unit(&unit).parking.go_on_due, "still to be told");
        w.units
            .set_state(&UnitId::new(&other), UnitState::Done)
            .unwrap();
        w.tick(5);
        assert_eq!(w.slot(&task), Slot::Taken);
        assert_eq!(w.after(5, "prompt", &session), 1);
        assert!(!w.unit(&unit).is_parked() && !w.unit(&unit).parking.go_on_due);
    });
}

#[test]
fn a_worker_whose_shared_daemon_answers_again_gets_its_place_back() {
    each(|mut w| {
        for parked in [false, true] {
            let (task, unit) = w.implementing();
            let session = format!("s-{task}");
            if parked {
                w.queue.park_unit(&UnitId::new(&unit), w.now).unwrap();
                w.fake.state(&session, SessionState::Stopped);
            }
            advance(&w.env(), &d1_looks(true)).unwrap();
            assert_eq!(w.blocks(&task), [BlockCause::Unreachable].into());
            w.now += 900;
            advance(&w.env(), &d1_looks(true)).unwrap();
            assert_eq!(w.slot(&task), Slot::Released);
            advance(&w.env(), &d1_looks(false)).unwrap();
            assert!(w.blocks(&task).is_empty());
            assert_eq!(w.slot(&task), Slot::Released, "the worker was not seen yet");
            w.look();
            w.look();
            w.tick(5);
            assert_eq!((w.slot(&task), w.dead_since(&task)), (Slot::Taken, None));
            for _ in 0..4 {
                w.look();
            }
            let calls = w.fake.called();
            let about = |kind: &str| format!("{kind} {session}");
            let of = |kind: &str| calls.iter().filter(|c| c.starts_with(&about(kind))).count();
            assert_eq!((of("prompt"), of("stop")), (1, 0), "{parked} {calls:?}");
            w.units
                .set_state(&UnitId::new(&unit), UnitState::Done)
                .unwrap();
            advance(&w.env(), &Projects::default()).unwrap();
            w.look();
            w.fake.called();
        }
    });
}

/// Of the four causes these two have no other test of the whole way back (SC-002, US2 scenarios 3 and 9).
#[test]
fn a_released_worker_whose_workspace_or_pod_is_back_gets_its_place_back() {
    for cause in [BlockCause::WorkspaceLost, BlockCause::Unreachable] {
        each(|mut w| {
            let (task, unit) = w.implementing();
            let session = format!("s-{task}");
            if cause == BlockCause::Unreachable {
                w.in_pod(&task, &unit, SessionPicks::default());
            }
            w.there(cause, &unit, false);
            w.look();
            w.look();
            advance(&w.env(), &Projects::default()).unwrap();
            assert_eq!(w.blocks(&task), [cause].into());
            assert_eq!(w.dead_since(&task), Some(w.now));
            w.now += 900;
            advance(&w.env(), &Projects::default()).unwrap();
            assert_eq!(w.slot(&task), Slot::Released, "{cause:?}");
            w.fake.called();
            w.there(cause, &unit, true);
            w.look();
            advance(&w.env(), &Projects::default()).unwrap();
            assert!(w.blocks(&task).is_empty(), "{cause:?}: one look");
            w.look();
            w.tick(5);
            assert_eq!(
                (w.slot(&task), w.dead_since(&task)),
                (Slot::Taken, None),
                "{cause:?}"
            );
            assert_eq!(w.after(4, "prompt", &session), 1, "{cause:?}");
        });
    }
}

/// The go-on that it is still owed is of the work that the move ended.
#[test]
fn a_move_of_a_worker_that_waits_for_its_place_takes_its_go_on_back() {
    each(|mut w| {
        w.saw(5, 0);
        w.only_one_implements();
        let (task, unit) = w.implementing();
        w.die(&task, &unit, UnitState::Stopped);
        w.implementing();
        w.fake.state(&format!("s-{task}"), SessionState::Working);
        w.look();
        w.look();
        assert_eq!(w.slot(&task), Slot::AfterHold { since: w.now });
        assert!(w.unit(&unit).parking.go_on_due);
        w.decide(&task, &unit, DecisionKind::RejectTodo);
        assert!(!w.unit(&unit).parking.go_on_due);
    });
}

/// Its host started again: the session is down, and the worker reported `done` before, so its exit
/// alone ends nothing.
#[test]
fn a_released_worker_that_is_down_after_its_machine_came_back_is_parked_or_marked() {
    each(|mut w| {
        w.saw(5, 0);
        for (returned, forgotten) in [(false, false), (true, false), (false, true)] {
            let (task, unit) = w.implementing();
            let session = format!("s-{task}");
            let caller = Caller::Worker {
                unit: Box::new(w.unit(&unit)),
                session: session.clone(),
            };
            let done = json!({"outcome": "succeeded", "prs": [{"number": 12}]});
            serve_message(&w.env(), &caller, "report_done", &done.to_string()).unwrap();
            let monitor = w.report(&unit);
            if returned {
                w.look();
                w.look();
                w.read(&monitor, "h1", Ci::Failing);
                w.look();
                w.fake.called();
                w.looks();
            }
            advance(&w.env(), &d1_looks(true)).unwrap();
            assert_eq!(w.blocks(&task), [BlockCause::Unreachable].into());
            w.now += 900;
            advance(&w.env(), &d1_looks(true)).unwrap();
            assert_eq!(w.slot(&task), Slot::Released);
            w.fake.state(&session, SessionState::Stopped);
            if forgotten {
                let mut snapshot = w.fake.snapshot.lock().unwrap();
                snapshot.sessions.retain(|s| s.id != session);
            }
            advance(&w.env(), &d1_looks(false)).unwrap();
            assert!(w.blocks(&task).is_empty());
            let needed = needed_units(&w.env()).unwrap();
            assert_eq!(needed.contains(&unit), returned);
            settle_exited(&w.message_env(), &[session], &needed).unwrap();
            advance(&w.env(), &Projects::default()).unwrap();
            w.look();
            w.look();
            w.tick(5);
            if returned {
                assert_eq!(w.blocks(&task), [BlockCause::WorkerStopped].into());
                assert_eq!(w.slot(&task), Slot::Released);
            } else {
                assert!(w.unit(&unit).is_parked());
                assert_eq!((w.slot(&task), w.dead_since(&task)), (Slot::Taken, None));
            }
            w.units
                .set_state(&UnitId::new(&unit), UnitState::Done)
                .unwrap();
            advance(&w.env(), &Projects::default()).unwrap();
        }
    });
}

#[test]
fn a_failed_worker_that_was_restarted_unseen_is_taken_back() {
    each(|w| {
        for told_by in ["a look", "its daemon", "its session", "its run"] {
            let (task, unit) = w.implementing();
            let session = format!("s-{task}");
            let id = UnitId::new(&unit);
            w.queue.note_run(&id, u32::MAX).unwrap();
            w.units
                .set_state(&UnitId::new(&unit), UnitState::Failed)
                .unwrap();
            advance(&w.env(), &Projects::default()).unwrap();
            w.queue.note_daemon_restarted("another").unwrap();
            w.queue.note_session_restarted("another", &session).unwrap();
            w.queue.note_session_restarted("d1", "another").unwrap();
            // The run it failed in is no new start (#3266).
            w.queue.note_run(&id, u32::MAX).unwrap();
            w.look();
            w.look();
            assert_eq!(w.unit(&unit).record.state, UnitState::Failed);
            match told_by {
                "its daemon" => w.queue.note_daemon_restarted("d1").unwrap(),
                "its run" => w.queue.note_run(&id, 7).unwrap(),
                "its session" => w.queue.note_session_restarted("d1", &session).unwrap(),
                _ => {
                    w.fake.process(&session, ProcessState::Starting);
                    w.look();
                    w.fake.process(&session, ProcessState::Up);
                }
            }
            w.look();
            w.look();
            assert_eq!(w.unit(&unit).record.state, UnitState::Running);
            assert!(w.blocks(&task).is_empty(), "{told_by}");
            assert_eq!(w.dead_since(&task), None);
            w.units
                .set_state(&UnitId::new(&unit), UnitState::Done)
                .unwrap();
            advance(&w.env(), &Projects::default()).unwrap();
        }
    });
}

#[test]
fn the_coordinator_is_told_which_marks_are_left_when_a_worker_runs_again() {
    each(|w| {
        let (task, unit) = w.implementing();
        let session = format!("s-{task}");
        w.question(&unit, &session);
        w.units
            .set_state(&UnitId::new(&unit), UnitState::Stopped)
            .unwrap();
        advance(&w.env(), &Projects::default()).unwrap();
        w.look();
        w.look();
        let all = w.messages.list(C).unwrap();
        let told: Vec<Value> = all
            .into_iter()
            .filter(|(m, _)| m.message.event_type.as_deref() == Some("item_unblocked"))
            .map(|(m, _)| serde_json::from_str(&m.message.body).unwrap())
            .collect();
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0]["cause"], "worker_stopped");
        assert_eq!(told[0]["still_blocked"], json!(["question"]), "{told:?}");
    });
}

/// US3 scenario 4: a restart that brings no session back, or is refused, leaves the item as it was,
/// also when it ended a live session of a failed worker.
#[test]
fn a_restart_that_fails_or_is_refused_leaves_the_worker_dead() {
    each(|mut w| {
        w.saw(5, 0);
        *w.fake.dead.lock().unwrap() = true;
        for state in [UnitState::Stopped, UnitState::Failed] {
            let (task, unit) = w.implementing();
            let session = format!("s-{task}");
            if state == UnitState::Failed {
                // Marked as failed while its session is live, and never seen down.
                w.fake.state(&session, SessionState::Idle);
                w.give_place_up(&task, &unit, state);
            } else {
                w.die(&task, &unit, state);
            }
            let is = |w: &World| (w.slot(&task), w.blocks(&task), w.dead_since(&task));
            let before = is(&w);
            assert!(before.1.len() == 1 && before.2.is_some(), "{before:?}");
            let looked = |w: &World| {
                for _ in 0..3 {
                    w.look();
                }
                advance(&w.env(), &Projects::default()).unwrap();
                is(w)
            };
            assert_eq!(refusal(&w, Named::Unit(&unit)), None);
            assert_eq!(looked(&w), before, "nobody restarted it");
            let again = w.fake.restart_session("d1", &session);
            w.runtime.block_on(again).unwrap();
            // What the orchestrator notes with each restart it orders.
            w.queue.note_session_restarted("d1", &session).unwrap();
            assert_eq!(looked(&w), before, "it did not come up");

            w.hold(&task);
            let refused = refusal(&w, Named::Unit(&unit)).unwrap();
            assert_eq!(refused.0, "on_hold");
            let (slot, blocks, since) = looked(&w);
            assert_eq!(slot, Slot::OnHold);
            assert_eq!((blocks, since), (before.1.clone(), before.2));

            let gone = |s: &Session| s.id != session;
            w.fake.snapshot.lock().unwrap().sessions.retain(gone);
            let (_, blocks, since) = looked(&w);
            assert_eq!((blocks, since), (before.1.clone(), before.2), "no session");
            let at = format!("d1:{}", task_branch(&task));
            let other = |l: &Location| l.id != at;
            w.fake.snapshot.lock().unwrap().locations.retain(other);
            let (_, blocks, since) = looked(&w);
            assert!(blocks.is_superset(&before.1), "{blocks:?}");
            assert_eq!(since, before.2, "no workspace");
            w.units
                .set_state(&UnitId::new(&unit), UnitState::Done)
                .unwrap();
            advance(&w.env(), &Projects::default()).unwrap();
        }
    });
}

/// The refusal of a restart while the resumed item waits for room changes nothing of it.
#[test]
fn a_restart_while_the_item_waits_for_room_is_refused() {
    each(|mut w| {
        w.saw(5, 0);
        w.only_one_implements();
        let (task, unit) = w.implementing();
        w.die(&task, &unit, UnitState::Stopped);
        w.hold(&task);
        w.implementing();
        w.resume(&task);
        let waits = w.slot(&task);
        assert!(matches!(waits, Slot::AfterHold { .. }), "{waits:?}");
        let refused = refusal(&w, Named::Unit(&unit)).unwrap();
        assert_eq!(refused.0, "waits_for_room");
        w.look();
        w.look();
        assert_eq!(w.slot(&task), waits);
        assert_eq!(w.fake.called(), Vec::<String>::new());
    });
}

// An answer to a worker that is parked while its item waits (#2899).

impl World {
    /// The coordinator's answer to the question of `unit`, stored for `session`.
    fn answered(&self, unit: &str, session: &str) {
        let message = NewMessage {
            coordinator: C.to_owned(),
            kind: MessageKind::Answer,
            from_session: "coord".to_owned(),
            to_session: Some(session.to_owned()),
            unit: Some(unit.to_owned()),
            request_id: "reply:q1".to_owned(),
            reply_to: None,
            subject: String::new(),
            body: "go".to_owned(),
            options: vec![],
            outcome: None,
            prs: vec![],
            event_type: None,
        };
        self.messages.insert(message, self.now).unwrap();
    }
}

#[test]
fn an_answer_resumes_a_worker_parked_in_ci_for_its_turn() {
    each(|mut w| {
        let (_, unit, session, _) = w.parked();
        w.answered(&unit, &session);
        w.look();
        assert_eq!(w.fake.called(), [format!("restart {session}")]);
        let typed = w.looks();
        assert_eq!(typed.len(), 1, "{typed:?}");
        assert!(typed[0].contains("read_inbox"), "{typed:?}");
        assert!(!w.unit(&unit).is_parked());

        // Its turn is over, the answer not acknowledged: parked again, and not resumed again.
        w.now += 60;
        assert_eq!(w.looks(), [format!("stop {session}")]);
        w.look();
        w.look();
        assert!(w.fake.called().is_empty());
    });
}

#[test]
fn an_answer_leaves_a_worker_stopped_while_its_task_is_on_hold_or_has_no_room() {
    each(|mut w| {
        let (task, unit, session, _) = w.parked();
        w.answered(&unit, &session);
        w.room = false;
        w.look();
        w.look();
        assert!(w.fake.called().is_empty(), "no room");
        w.room = true;
        w.hold(&task);
        w.look();
        w.look();
        assert!(w.fake.called().is_empty(), "on hold");
    });
}

/// #3552: one stored while the worker was not parked yet, and never read before the park, is
/// delivered too.
#[test]
fn an_answer_stored_before_the_park_and_never_read_resumes_the_worker_once() {
    each(|mut w| {
        let (_, unit, session, _) = w.parked();
        w.now -= 600;
        w.answered(&unit, &session);
        w.now += 600;
        w.look();
        assert_eq!(w.fake.called(), [format!("restart {session}")]);
        assert_eq!(w.looks().len(), 1);

        w.now += 60;
        assert_eq!(w.looks(), [format!("stop {session}")]);
        w.look();
        w.look();
        assert!(w.fake.called().is_empty(), "tried once");
    });
}

/// #3552: the block goes with the answer, whether or not its worker can be brought back to read it.
#[test]
fn a_question_stops_blocking_once_answered_before_its_parked_worker_reads_it() {
    each(|mut w| {
        let (task, unit, session, _) = w.parked();
        let question = NewMessage {
            coordinator: C.to_owned(),
            kind: MessageKind::Question,
            from_session: session.clone(),
            to_session: None,
            unit: Some(unit.clone()),
            request_id: "q1".to_owned(),
            reply_to: None,
            subject: "which?".to_owned(),
            body: String::new(),
            options: vec![],
            outcome: None,
            prs: vec![],
            event_type: None,
        };
        let Insert::New(question) = w.messages.insert(question, w.now).unwrap() else {
            panic!("a new question")
        };
        let blocked = |w: &World| {
            advance(&w.env(), &Projects::default()).unwrap();
            let blocks = w.queue.get(&task).unwrap().unwrap().blocks();
            blocks.contains(&BlockCause::Question)
        };
        assert!(blocked(&w));

        w.room = false;
        let by = AnsweredBy::Coordinator;
        assert!(w.messages.claim_answer(&question.id, &by, "a").unwrap());
        w.answered(&unit, &session);
        assert!(!blocked(&w));
    });
}

/// #3178: the user's feedback on the changes brings a parked worker back as an answer does, and
/// leaves its item where it is.
#[test]
fn feedback_resumes_a_worker_parked_in_ci_without_moving_its_item() {
    each(|w| {
        let (task, unit, session, _) = w.parked();
        let message = NewMessage {
            coordinator: C.to_owned(),
            kind: MessageKind::Event,
            from_session: "runtime".to_owned(),
            to_session: Some(session.clone()),
            unit: Some(unit.clone()),
            request_id: "feedback-1".to_owned(),
            reply_to: None,
            subject: String::new(),
            body: "rename it".to_owned(),
            options: vec![],
            outcome: None,
            prs: vec![],
            event_type: Some("feedback".to_owned()),
        };
        w.messages.insert(message, w.now).unwrap();
        let before = w.queue.get(&task).unwrap().unwrap().phase_text();
        w.look();
        assert_eq!(w.fake.called(), [format!("restart {session}")]);
        assert_eq!(w.queue.get(&task).unwrap().unwrap().phase_text(), before);
    });
}
