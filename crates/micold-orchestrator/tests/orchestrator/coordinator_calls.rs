//! `CoordinatorCall` served over a recording directory (#2778 M2, FR-010, FR-012, FR-013, FR-016):
//! `create_worktree` through the real start flow and [`LinkStartOps`], and every tool `serve_tool`
//! answers, with the stores in memory and the reservations in SQLite.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use futures_util::future::{BoxFuture, FutureExt};
use micold_core::access::worker_access::{AuthorAccess, ProjectAccess};
use micold_core::coordination::coordinator::{CoordinatorChoices, NewCoordinator, SessionPicks};
use micold_core::coordination::placement::{Candidate, PlacedRepository};
use micold_core::coordination::unit::{CoordinatorId, NewUnit, UnitState, UnitWorkspace};
use micold_core::coordination::work_order::TaskId;
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::{
    CoordinatorStore, MemoryCoordinatorStore, MemoryUnitStore, UnitStore,
};
use micold_core::platform::client_api::messages::{
    ContentEntry, CoordinatorChoicesWire, ErrorCode, Location, NewSessionKind, Project, Snapshot,
};
use micold_core::platform::protocol::messages::{
    ClientMsg, CoordinatorCallError, OperationResult, TaskFlowRef,
};
use micold_core::sessions::structured::model::ModelChoice;
use micold_core::workspaces::multi_repository::{Warning, WorkspacePlan};
use micold_orchestrator::coordination::coordinator_calls::{
    serve_tool, CallerRole, ProjectKey, ToolEnv,
};
use micold_orchestrator::coordination::daemons::*;
use micold_orchestrator::coordination::operations::create_worktree::{
    run as create_worktree, CallEnv,
};
use micold_orchestrator::coordination::operations::workers::ProjectFacts;
use micold_orchestrator::coordination::placing::apply_room;
use micold_orchestrator::coordination::queue_store::SqlQueueStore;
use micold_orchestrator::coordination::reservations_store::{Reserve, SqlReservationStore};
use micold_orchestrator::coordination::start_flow::{StartOps, INTERNAL_CAUSE};
use micold_orchestrator::coordination::task_flows_store::HandedFlow;
use micold_orchestrator::fleet::directory::{ApiError, CreateOptions};
use micold_orchestrator::fleet::link_start::{
    project_holding, root_name, LinkStartOps, WorkspaceAsk,
};
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::workspaces::workspace_warnings::WorkspaceWarnings;
use tokio::runtime::{Handle, Runtime};

const API_URL: &str = "https://github.com/o/api";
const WEB_URL: &str = "https://github.com/o/web";
const API_ID: &str = "remote:github.com/o/api";
const WEB_ID: &str = "remote:github.com/o/web";
const IDENTITY: &str = "proj-id";

/// A directory that records what it is asked and fails the operations in `fail`.
#[derive(Default)]
struct Fake {
    snapshot: Mutex<Snapshot>,
    log: Mutex<Vec<String>>,
    asks: Mutex<Vec<WorkspaceAsk>>,
    fail: Mutex<BTreeSet<&'static str>>,
    output: Mutex<Vec<ContentEntry>>,
    /// What `start_session` answers.
    lifecycle: Mutex<&'static str>,
    /// `provision_workspace` answers `Ack` instead of a provisioned session.
    ack_provision: Mutex<bool>,
    /// What `end_session` refuses with.
    end_refusal: Mutex<Option<ApiError>>,
}

impl Fake {
    fn note(&self, line: String) {
        self.log.lock().unwrap().push(line);
    }

    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    fn fail(&self, op: &'static str) {
        self.fail.lock().unwrap().insert(op);
    }

    fn check(&self, op: &'static str) -> Result<(), ApiError> {
        if self.fail.lock().unwrap().contains(op) {
            return Err(ApiError::new(ErrorCode::Internal, "host d1 failed: boom"));
        }
        Ok(())
    }
}

impl ListSessions for Fake {
    fn list(&self) -> BoxFuture<'_, Snapshot> {
        let snapshot = self.snapshot.lock().unwrap().clone();
        async move { snapshot }.boxed()
    }
}

impl ReadSession for Fake {
    fn read_session<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<Vec<ContentEntry>, ApiError>> {
        self.note(format!("read_session {daemon} {project} {session}"));
        let out = self
            .check("read_session")
            .map(|()| self.output.lock().unwrap().clone());
        async move { out }.boxed()
    }
}

impl MakeWorktree for Fake {
    fn create_worktree<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        branch: &'a str,
    ) -> BoxFuture<'a, Result<String, ApiError>> {
        self.note(format!("create_worktree {daemon} {project} {branch}"));
        let out = self
            .check("create_worktree")
            .map(|()| format!("loc:{project}:{branch}"));
        async move { out }.boxed()
    }
}

impl RemoveWorktree for Fake {
    fn remove_worktree<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.note(format!("remove_worktree {daemon} {project} {location}"));
        let out = self.check("remove_worktree");
        async move { out }.boxed()
    }
}

impl HandFlow for Fake {
    fn put_task_flow<'a>(
        &'a self,
        daemon: &'a str,
        flow: &'a HandedFlow,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.note(format!("put_task_flow {daemon} {}", flow.flow.digest));
        let out = self.check("put_task_flow");
        async move { out }.boxed()
    }
}

impl OpenSession for Fake {
    fn create_session<'a>(
        &'a self,
        daemon: &'a str,
        project: &'a str,
        location: &'a str,
        kind: &'a NewSessionKind,
        options: CreateOptions<'a>,
    ) -> BoxFuture<'a, Result<String, ApiError>> {
        self.note(format!(
            "create_session {daemon} {project} {location} {kind:?} prompt={:?}{}",
            options.prompt,
            options
                .flow
                .map(|flow| format!(" flow={:?}", Some(&flow.digest)))
                .unwrap_or_default()
        ));
        let out = self.check("create_session").map(|()| "sess-1".to_owned());
        async move { out }.boxed()
    }
}

impl StartSession for Fake {
    fn start_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<&'static str, ApiError>> {
        self.note(format!("start_session {daemon} {session}"));
        let out = self
            .check("start_session")
            .map(|()| *self.lifecycle.lock().unwrap());
        async move { out }.boxed()
    }
}

impl EndSession for Fake {
    fn end_session<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.note(format!("end_session {daemon} {session}"));
        let refused = self.end_refusal.lock().unwrap().clone();
        let out = refused.map_or_else(|| self.check("end_session"), Err);
        async move { out }.boxed()
    }
}

impl PickModel for Fake {
    fn set_effort<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        effort: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.note(format!("set_effort {daemon} {session} {effort:?}"));
        async { Ok(()) }.boxed()
    }

    fn set_model<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        model: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.note(format!("set_model {daemon} {session} {model:?}"));
        let out = self.check("set_model");
        async move { out }.boxed()
    }
}

impl SendPrompt for Fake {
    fn send_prompt<'a>(
        &'a self,
        daemon: &'a str,
        session: &'a str,
        text: &'a str,
    ) -> BoxFuture<'a, Result<(), ApiError>> {
        self.note(format!("send_prompt {daemon} {session} {text}"));
        let out = self.check("send_prompt");
        async move { out }.boxed()
    }
}

impl LayOutWorkspace for Fake {
    fn provision_workspace<'a>(
        &'a self,
        daemon: &'a str,
        ask: WorkspaceAsk,
    ) -> BoxFuture<'a, Result<OperationResult, ApiError>> {
        self.note(format!("provision_workspace {daemon}"));
        self.asks.lock().unwrap().push(ask);
        let out = self.check("provision_workspace").map(|()| {
            if *self.ack_provision.lock().unwrap() {
                OperationResult::Ack
            } else {
                OperationResult::WorkspaceProvisioned {
                    session: micold_core::sessions::session::SessionId::new(),
                    plan: WorkspacePlan {
                        harness: Some("api".to_owned()),
                        warnings: vec![Warning::Ignored {
                            repository: "web".to_owned(),
                            item: "hooks".to_owned(),
                        }],
                        ..WorkspacePlan::default()
                    },
                }
            }
        });
        async move { out }.boxed()
    }
}

pub(crate) struct World {
    rt: Runtime,
    dir: Arc<Fake>,
    coordinators: MemoryCoordinatorStore,
    units: MemoryUnitStore,
    reservations: SqlReservationStore,
    warnings: WorkspaceWarnings,
    coordinator: CoordinatorId,
    /// The sessions the exit watch found lost (#2823).
    lost: Mutex<BTreeSet<String>>,
    /// The workers' default model of Settings (#2992).
    worker_model: ModelChoice,
    _tmp: tempfile::TempDir,
}

fn project(daemon: &str, identity: &str) -> Project {
    Project {
        id: format!("p-{}", identity.rsplit('/').next().unwrap()),
        daemon_id: daemon.to_owned(),
        name: "p".to_owned(),
        clone: None,
        identity: identity.to_owned(),
        coordinator: None,
    }
}

fn session(
    id: &str,
    location: &str,
    model: Option<&str>,
) -> micold_core::platform::client_api::messages::Session {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "location_id": location,
        "name": "n",
        "kind": "structured",
        "state": "idle",
        "reachable": true,
        "model": model,
    }))
    .unwrap()
}

/// A project that misses nothing.
pub(crate) fn with_all(project: &str) -> Result<ProjectAccess, CoordinatorCallError> {
    Ok(ProjectAccess {
        project: project.to_owned(),
        repositories: vec![],
        author: AuthorAccess::Project,
    })
}

impl World {
    pub(crate) fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let db = StoreHandle::open_sqlite(tmp.path()).unwrap();
        let coordinators = MemoryCoordinatorStore::default();
        let record = coordinators
            .create(
                NewCoordinator::new("c1", vec!["shop".to_owned()]).unwrap(),
                "client:owner",
            )
            .unwrap();
        let dir = Arc::new(Fake::default());
        dir.snapshot.lock().unwrap().projects = vec![project("d1", API_ID), project("d1", WEB_ID)];
        Self {
            rt: Runtime::new().unwrap(),
            lost: Mutex::default(),
            worker_model: ModelChoice::Default,
            dir,
            coordinators,
            units: MemoryUnitStore::default(),
            reservations: SqlReservationStore::new(Arc::clone(&db), TenantId::default()),
            warnings: WorkspaceWarnings::new(db, TenantId::default()),
            coordinator: record.id,
            _tmp: tmp,
        }
    }

    fn handle(&self) -> Handle {
        self.rt.handle().clone()
    }

    fn ops(&self, prompt: Option<&str>) -> LinkStartOps {
        let projects = self.dir.snapshot.lock().unwrap().projects.clone();
        LinkStartOps::new(
            self.dir.clone(),
            self.handle(),
            projects,
            "claude",
            prompt.map(str::to_owned),
        )
    }

    /// How often a daemon was asked for anything.
    pub(crate) fn asked(&self) -> usize {
        self.dir.log().len()
    }

    /// `daemon` holds the repository `api` too.
    pub(crate) fn hosts(&self, daemon: &str) {
        let mut snapshot = self.dir.snapshot.lock().unwrap();
        snapshot.projects.push(project(daemon, API_ID));
    }

    /// The daemon of the one unit recorded.
    pub(crate) fn unit_daemon(&self) -> String {
        self.units.units().unwrap()[0].daemon.clone()
    }

    pub(crate) fn caller(&self) -> CallerRole {
        CallerRole::Coordinator(self.coordinator.clone())
    }

    /// `create_worktree` for project `shop` over `repos`, placed on `d1`.
    pub(crate) fn create(
        &self,
        caller: &CallerRole,
        args: &str,
        repos: Vec<PlacedRepository>,
    ) -> Result<String, CoordinatorCallError> {
        self.create_with(caller, args, repos, &["d1"], with_all(args))
    }

    /// [`Self::create`] with what the project gives its worker; the daemons of `authored` have a git
    /// author; `d2` is there only when it has, and is fuller than `d1`.
    pub(crate) fn create_with(
        &self,
        caller: &CallerRole,
        args: &str,
        repos: Vec<PlacedRepository>,
        authored: &[&str],
        access: Result<ProjectAccess, CoordinatorCallError>,
    ) -> Result<String, CoordinatorCallError> {
        let ops = self.ops(None);
        let access = |_: &str| access.clone();
        let hosts = [("d1", 0), ("d2", 5)];
        let there = hosts
            .iter()
            .filter(|(d, _)| *d == "d1" || authored.contains(d));
        let candidates: Vec<Candidate> = there
            .map(|&(daemon, load)| Candidate {
                daemon: daemon.to_owned(),
                healthy: true,
                current_version: true,
                headroom: true,
                load,
                placements: repos.iter().map(|r| r.id.clone()).collect(),
                clonable: BTreeSet::new(),
                git_author: Some(authored.contains(&daemon)),
            })
            .collect();
        let project = |name: &str| {
            (name == "shop" || name == IDENTITY).then(|| ProjectKey {
                identity: IDENTITY.to_owned(),
                name: "shop".to_owned(),
            })
        };
        let repositories = |_: &str| repos.clone();
        let harness = |_: &str| Some("api".to_owned());
        let env = CallEnv {
            coordinators: &self.coordinators,
            units: &self.units,
            reservations: &self.reservations,
            ops: &ops,
            candidates: &candidates,
            project: &project,
            repositories: &repositories,
            harness: &harness,
            access: &access,
            warnings: Some(&self.warnings),
            worker_model: self.worker_model.clone(),
            now: 1_000,
        };
        create_worktree(&env, caller, args)
    }

    fn tool(
        &self,
        caller: &CallerRole,
        tool: &str,
        args: &str,
    ) -> Result<String, CoordinatorCallError> {
        self.tool_counting(None, caller, tool, args)
    }

    /// [`Self::tool`] with the store that holds the capacity version.
    fn tool_counting(
        &self,
        queue: Option<&SqlQueueStore>,
        caller: &CallerRole,
        tool: &str,
        args: &str,
    ) -> Result<String, CoordinatorCallError> {
        let projects = vec![
            ProjectFacts {
                name: "shop".to_owned(),
                identity: IDENTITY.to_owned(),
                repositories: vec![
                    ("api".to_owned(), Some(API_URL.to_owned())),
                    ("web".to_owned(), None),
                ],
            },
            ProjectFacts {
                name: "other".to_owned(),
                identity: "other-id".to_owned(),
                repositories: vec![("x".to_owned(), None)],
            },
        ];
        let env = ToolEnv {
            coordinators: &self.coordinators,
            units: &self.units,
            directory: &*self.dir,
            projects: &projects,
            messages: None,
            lost: self.lost.lock().unwrap().clone(),
            queue,
            outbox: None,
        };
        serve_tool(&env, &self.handle(), caller, tool, args)
    }

    /// A running unit `shop / feat` of the caller with session `s1` at location `loc1`.
    fn running_unit(&self) {
        self.units
            .start_unit(
                NewUnit::new(IDENTITY, "feat", "d1")
                    .unwrap()
                    .for_coordinator(self.coordinator.clone())
                    .with_session("s1"),
            )
            .unwrap();
        let mut snapshot = self.dir.snapshot.lock().unwrap();
        snapshot.sessions = vec![session("s1", "loc1", Some("opus"))];
        snapshot.locations = vec![Location {
            id: "loc1".to_owned(),
            project_id: "p-api".to_owned(),
            name: "feat".to_owned(),
            branch: "feat".to_owned(),
            is_default: false,
            status: Default::default(),
            parent_id: None,
        }];
    }
}

pub(crate) fn api() -> PlacedRepository {
    PlacedRepository {
        id: API_ID.to_owned(),
        label: "api".to_owned(),
        url: Some(API_URL.to_owned()),
    }
}

pub(crate) fn web() -> PlacedRepository {
    PlacedRepository {
        id: WEB_ID.to_owned(),
        label: "web".to_owned(),
        url: Some(WEB_URL.to_owned()),
    }
}

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn entry(seq: u64) -> ContentEntry {
    serde_json::from_value(serde_json::json!({
        "seq": seq, "role": "assistant", "kind": "text", "text": format!("line {seq}"),
    }))
    .unwrap()
}

// ---- LinkStartOps ----

#[test]
fn a_worktree_is_made_on_the_project_holding_the_repository_and_the_session_starts_in_it() {
    let w = World::new();
    let ops = w.ops(Some("do it"));
    let location = ops.create_worktree("d1", &api(), "feat").unwrap();
    assert_eq!(location, "loc:p-api:feat");
    let session = ops
        .start_session("d1", std::slice::from_ref(&location))
        .unwrap();
    assert_eq!(session, "sess-1");
    assert_eq!(
        w.dir.log(),
        [
            "create_worktree d1 p-api feat",
            "create_session d1 p-api loc:p-api:feat Provider(\"claude\") prompt=Some(\"do it\")",
        ]
    );
}

#[test]
fn a_repository_no_project_holds_is_refused_by_label_and_a_foreign_location_is_unknown() {
    let w = World::new();
    let ops = w.ops(None);
    let stranger = PlacedRepository {
        id: "remote:github.com/o/none".to_owned(),
        label: "none".to_owned(),
        url: Some("https://github.com/o/none".to_owned()),
    };
    assert_eq!(
        ops.create_worktree("d1", &stranger, "feat").unwrap_err(),
        "repository none is not on this host"
    );
    assert_eq!(
        ops.start_session("d1", &["elsewhere".to_owned()])
            .unwrap_err(),
        "worktree unknown to this start"
    );
    assert!(w.dir.log().is_empty());
}

#[test]
fn a_directory_failure_reaches_the_start_flow_as_its_message() {
    let w = World::new();
    let ops = w.ops(None);
    w.dir.fail("create_worktree");
    assert_eq!(
        ops.create_worktree("d1", &api(), "feat").unwrap_err(),
        "host d1 failed: boom"
    );
    let ops = w.ops(None);
    let location = {
        w.dir.fail.lock().unwrap().clear();
        ops.create_worktree("d1", &api(), "feat").unwrap()
    };
    w.dir.fail("create_session");
    assert_eq!(
        ops.start_session("d1", &[location]).unwrap_err(),
        "host d1 failed: boom"
    );
}

#[test]
fn only_a_worktree_this_start_made_is_removed_and_a_failed_removal_or_stop_is_tolerated() {
    let w = World::new();
    let ops = w.ops(None);
    let location = ops.create_worktree("d1", &api(), "feat").unwrap();
    ops.remove_worktree("d1", "never-made");
    assert_eq!(w.dir.log().len(), 1, "an unknown path asks nothing");
    w.dir.fail("remove_worktree");
    ops.remove_worktree("d1", &location);
    w.dir.fail("end_session");
    ops.stop_session("d1", "sess-1");
    assert_eq!(
        w.dir.log()[1..],
        [
            "remove_worktree d1 p-api loc:p-api:feat",
            "end_session d1 sess-1"
        ]
    );
    ops.remove_worktree("d1", &location);
    assert_eq!(
        w.dir.log().len(),
        3,
        "the location is forgotten once removed"
    );
}

#[test]
fn a_session_over_several_worktrees_asks_the_daemon_to_lay_the_workspace_out_once() {
    let w = World::new();
    let ops = w.ops(Some("go"));
    let labels = vec!["api".to_owned(), "web".to_owned()];
    ops.prepare_workspace("shop / feat", &labels, Some("api"));
    let worktrees = vec!["loc-a".to_owned(), "loc-w".to_owned()];
    let session = ops.start_session("d1", &worktrees).unwrap();
    assert!(!session.is_empty());
    let asks = w.dir.asks.lock().unwrap().clone();
    assert_eq!(asks.len(), 1);
    assert_eq!(asks[0].unit, root_name("shop / feat"));
    assert_eq!(asks[0].name, "shop / feat");
    assert_eq!(asks[0].first_prompt, "go");
    assert_eq!(asks[0].harness, "api");
    assert_eq!(
        asks[0].worktrees,
        [
            ("api".to_owned(), "loc-a".to_owned()),
            ("web".to_owned(), "loc-w".to_owned())
        ]
    );
    let plan = ops.take_workspace_plan().expect("the plan of the start");
    assert_eq!(plan.harness.as_deref(), Some("api"));
    assert!(ops.take_workspace_plan().is_none(), "taken once");
}

#[test]
fn a_workspace_start_without_a_harness_or_a_root_or_an_answer_is_refused() {
    let w = World::new();
    let ops = w.ops(None);
    let two = vec!["a".to_owned(), "b".to_owned()];
    assert_eq!(
        ops.start_session("d1", &two).unwrap_err(),
        "a workspace needs a harness repository"
    );
    ops.prepare_workspace("u", &["a".to_owned()], Some("a"));
    assert_eq!(
        ops.start_session("d1", &two).unwrap_err(),
        "a session over several worktrees needs a workspace root"
    );
    ops.prepare_workspace("u", &two, Some("a"));
    *w.dir.ack_provision.lock().unwrap() = true;
    assert_eq!(
        ops.start_session("d1", &two).unwrap_err(),
        "the daemon gave no workspace session"
    );
    w.dir.fail("provision_workspace");
    assert_eq!(
        ops.start_session("d1", &two).unwrap_err(),
        "host d1 failed: boom"
    );
}

#[test]
fn a_workspace_ask_is_the_provision_message_with_its_request_id() {
    let ask = WorkspaceAsk {
        project: None,
        unit: "root".to_owned(),
        name: "shop / feat".to_owned(),
        provider: micold_core::sessions::session::AiCli::ClaudeCode,
        first_prompt: "hi".to_owned(),
        worktrees: vec![("api".to_owned(), "/w/api".to_owned())],
        harness: "api".to_owned(),
        picks: Default::default(),
        flow: Some(flow().flow),
        replaces: true,
    };
    let ClientMsg::WorkspaceProvision {
        req,
        unit,
        name,
        first_prompt,
        worktrees,
        harness,
        flow: named,
        allow_additional_session,
        ..
    } = ask.into_message(7, None)
    else {
        panic!("not a WorkspaceProvision")
    };
    assert_eq!(
        (req, unit.as_str(), name.as_str(), first_prompt.as_str()),
        (7, "root", "shop / feat", "hi")
    );
    assert_eq!(worktrees, [("api".to_owned(), "/w/api".to_owned())]);
    assert_eq!(harness, "api");
    assert_eq!(named, Some(flow().flow));
    assert!(allow_additional_session);
}

/// The flow of a task.
fn flow() -> HandedFlow {
    HandedFlow {
        flow: TaskFlowRef {
            task: TaskId::new("t-1"),
            digest: "d1ge57".to_owned(),
        },
        bundle: "{}".to_owned(),
        context: "{}".to_owned(),
    }
}

/// #3060 (FR-015): the daemon has the flow before anything is made there, and the session names it,
/// over one repository and over several.
#[test]
fn a_start_hands_the_flow_first_and_its_session_names_it() {
    let w = World::new();
    let ops = w.ops(None).with_flow(Some(flow()));
    ops.hand_flow("d1").unwrap();
    let made = ops.create_worktree("d1", &api(), "feat").unwrap();
    ops.start_session("d1", &[made]).unwrap();
    let log = w.dir.log();
    assert_eq!(log[0], "put_task_flow d1 d1ge57");
    assert!(log[2].ends_with("flow=Some(\"d1ge57\")"), "{log:?}");
    let two = ["a".to_owned(), "b".to_owned()];
    ops.prepare_workspace("u", &two, Some("a"));
    ops.start_session("d1", &two).unwrap();
    let asked = w.dir.asks.lock().unwrap().pop().unwrap();
    assert_eq!(asked.flow, Some(flow().flow));

    w.dir.fail("put_task_flow");
    assert!(ops.hand_flow("d1").is_err());
    let without = w.ops(None);
    without.hand_flow("d1").unwrap();
}

#[test]
fn a_project_with_a_coordinator_is_never_the_one_holding_a_repository() {
    let mut p = project("d1", API_ID);
    p.coordinator = Some("c".to_owned());
    assert!(project_holding(&[p], "d1", &api()).is_none());
}

// ---- create_worktree ----

#[test]
fn a_coordinator_creates_a_worktree_and_the_unit_is_recorded_with_its_session() {
    let w = World::new();
    let out = w
        .create(
            &w.caller(),
            r#"{"project":"shop","branch":"feat"}"#,
            vec![api()],
        )
        .unwrap();
    assert_eq!(json(&out)["ref"], "shop / feat");
    let unit = w.units.live_unit(IDENTITY, "feat").unwrap().unwrap();
    assert_eq!(unit.session_id.as_deref(), Some("sess-1"));
    assert_eq!(unit.daemon, "d1");
    assert_eq!(unit.record.coordinator, w.coordinator);
    assert!(unit.workspace.is_none());
    assert_eq!(w.reservations.held("d1", 1_000).unwrap(), 0);
}

#[test]
fn a_worker_an_unselected_project_and_bad_arguments_are_refused_before_anything_starts() {
    let w = World::new();
    let call = |caller: &CallerRole, args: &str| w.create(caller, args, vec![api()]).unwrap_err();
    assert_eq!(
        call(&CallerRole::Worker, r#"{"project":"shop","branch":"b"}"#).code,
        "worker_create_worktree"
    );
    let outsider = CallerRole::Coordinator(CoordinatorId::new("nobody"));
    assert_eq!(
        call(&outsider, r#"{"project":"shop","branch":"b"}"#).code,
        "not_found"
    );
    let other = call(&w.caller(), r#"{"project":"other","branch":"b"}"#);
    assert_eq!(other.code, "project_not_assigned");
    assert!(other.message.contains("other"), "{}", other.message);
    assert_eq!(call(&w.caller(), "not json").code, "invalid_argument");
    assert_eq!(
        call(&w.caller(), r#"{"project":"shop","branch":"  "}"#).message,
        "branch must be one non-empty string"
    );
    assert_eq!(
        w.create(&w.caller(), r#"{"project":"shop","branch":"b"}"#, vec![])
            .unwrap_err()
            .code,
        "not_found"
    );
    assert!(w.dir.log().is_empty());
}

#[test]
fn a_start_no_host_can_complete_is_no_capacity_naming_the_repository_and_no_host() {
    let w = World::new();
    w.dir.fail("create_worktree");
    let error = w
        .create(
            &w.caller(),
            r#"{"project":"shop","branch":"feat"}"#,
            vec![api()],
        )
        .unwrap_err();
    assert_eq!(error.code, "no_capacity");
    assert_eq!(
        error.message,
        "repository api cannot be reached by any host with room"
    );
    assert!(w.units.live_unit(IDENTITY, "feat").unwrap().is_none());
    assert_eq!(w.reservations.held("d1", 1_000).unwrap(), 0, "released");
}

#[test]
fn a_start_in_flight_for_the_same_unit_is_refused_as_no_capacity() {
    let w = World::new();
    let Reserve::Held(_) = w
        .reservations
        .reserve("d1", &format!("{IDENTITY} / feat"), 1_000)
        .unwrap()
    else {
        panic!("reserved")
    };
    let error = w
        .create(
            &w.caller(),
            r#"{"project":"shop","branch":"feat"}"#,
            vec![api()],
        )
        .unwrap_err();
    assert_eq!(error.code, "no_capacity");
    assert_eq!(error.message, "a start of this unit is already in flight");
}

#[test]
fn a_unit_the_store_refuses_stops_its_session_and_removes_its_worktree() {
    let w = World::new();
    let args = r#"{"project":"shop","branch":"feat"}"#;
    w.create(&w.caller(), args, vec![api()]).unwrap();
    let error = w.create(&w.caller(), args, vec![api()]).unwrap_err();
    assert_eq!(error.code, "internal");
    assert_eq!(error.message, INTERNAL_CAUSE);
    let log = w.dir.log();
    assert_eq!(
        log[log.len() - 2..],
        [
            "end_session d1 sess-1",
            "remove_worktree d1 p-api loc:p-api:feat"
        ]
    );
}

#[test]
fn a_workspace_over_two_repositories_records_its_sources_harness_and_warnings() {
    let w = World::new();
    let out = w
        .create(
            &w.caller(),
            r#"{"project":"shop","branch":"feat"}"#,
            vec![web(), api()],
        )
        .unwrap();
    assert_eq!(json(&out)["ref"], "shop / feat");
    let unit = w.units.live_unit(IDENTITY, "feat").unwrap().unwrap();
    let UnitWorkspace {
        repositories,
        harness,
        sources,
    } = unit.workspace.expect("a workspace");
    assert_eq!(repositories, ["api", "web"]);
    assert_eq!(harness.as_deref(), Some("api"));
    assert_eq!(
        sources,
        [
            ("api".to_owned(), "loc:p-api:feat".to_owned()),
            ("web".to_owned(), "loc:p-web:feat".to_owned())
        ]
    );
    let stored = w.warnings.list(IDENTITY).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].kind, "ignored_item");
    assert_eq!(stored[0].last_seen, 1_000);
}

#[test]
fn a_workspace_the_daemon_cannot_lay_out_removes_every_worktree_it_made() {
    let w = World::new();
    w.dir.fail("provision_workspace");
    let error = w
        .create(
            &w.caller(),
            r#"{"project":"shop","branch":"feat"}"#,
            vec![api(), web()],
        )
        .unwrap_err();
    assert_eq!(error.code, "no_capacity");
    let log = w.dir.log();
    assert_eq!(
        log[log.len() - 2..],
        [
            "remove_worktree d1 p-web loc:p-web:feat",
            "remove_worktree d1 p-api loc:p-api:feat"
        ],
        "in reverse of their creation"
    );
}

#[test]
fn room_counts_the_running_units_and_the_reservations_of_each_daemon() {
    let w = World::new();
    w.running_unit();
    w.reservations.reserve("d2", "k", 1_000).unwrap();
    let candidate = |daemon: &str| Candidate {
        daemon: daemon.to_owned(),
        healthy: true,
        current_version: true,
        headroom: false,
        load: 99,
        placements: BTreeSet::new(),
        clonable: BTreeSet::new(),
        git_author: Some(false),
    };
    let mut candidates = [candidate("d1"), candidate("d2"), candidate("d3")];
    apply_room(
        &mut candidates,
        &Default::default(),
        &w.units,
        &w.reservations,
        1_000,
    )
    .unwrap();
    let got: Vec<_> = candidates.iter().map(|c| (c.headroom, c.load)).collect();
    assert_eq!(got, [(true, 1), (true, 1), (true, 0)]);
}

// ---- serve_tool ----

#[test]
fn the_neighbourhood_lists_the_selected_projects_with_their_repositories_and_no_daemon() {
    let w = World::new();
    let out = json(&w.tool(&w.caller(), "neighbourhood", "{}").unwrap());
    assert_eq!(out["role"], "coordinator");
    assert_eq!(out["name"], "c1");
    assert_eq!(
        out["projects"],
        serde_json::json!([{"project": "shop", "repositories": [
            {"label": "api", "url": API_URL}, {"label": "web", "url": null}
        ]}])
    );
}

#[test]
fn a_coordinator_reads_its_running_units_and_one_unit_by_ref() {
    let w = World::new();
    w.running_unit();
    let list = json(&w.tool(&w.caller(), "list_sessions", "{}").unwrap());
    let row = serde_json::json!({
        "ref": "shop / feat", "state": "running", "session": "s1", "running": true, "model": "opus",
    });
    let mut listed = row.clone();
    listed["last_text"] = serde_json::Value::Null;
    listed["question_open"] = false.into();
    assert_eq!(list["sessions"], serde_json::json!([listed]));
    let one = json(
        &w.tool(&w.caller(), "get_session", r#"{"ref":"shop / feat"}"#)
            .unwrap(),
    );
    assert_eq!(one, row);
}

/// #2902: a row says what its session said last, on one short line, and whether it waits.
#[test]
fn a_listed_session_carries_its_last_text_and_an_open_question() {
    use micold_core::platform::client_api::messages::SessionState;
    let w = World::new();
    w.running_unit();
    let mut said = entry(1);
    said.text = format!("Done.\n\n{}", "é".repeat(500));
    let mut asked = entry(2);
    asked.role = micold_core::platform::client_api::messages::Role::User;
    *w.dir.output.lock().unwrap() = vec![said, asked];
    let row = || json(&w.tool(&w.caller(), "list_sessions", "{}").unwrap())["sessions"][0].clone();

    let last = row()["last_text"].as_str().unwrap().to_owned();
    assert!(last.starts_with("Done. éé"), "{last}");
    assert_eq!(last.chars().count(), 200);
    assert!(last.ends_with('…'));
    assert_eq!(row()["question_open"], false);

    w.dir.snapshot.lock().unwrap().sessions[0].state = SessionState::Waiting;
    assert_eq!(row()["question_open"], true);

    w.dir.fail("read_session");
    assert_eq!(row()["last_text"], serde_json::Value::Null);
}

#[test]
fn a_ref_of_nothing_or_of_another_coordinator_is_not_found_and_a_missing_ref_is_invalid() {
    let w = World::new();
    w.running_unit();
    let get = |caller: &CallerRole, args: &str| w.tool(caller, "get_session", args).unwrap_err();
    assert_eq!(
        get(&w.caller(), r#"{"ref":"shop / nope"}"#).code,
        "not_found"
    );
    assert_eq!(get(&w.caller(), r#"{"ref":"no-slash"}"#).code, "not_found");
    assert_eq!(get(&w.caller(), "{}").code, "invalid_argument");
    assert_eq!(get(&w.caller(), "[").code, "invalid_argument");
    let rival = w
        .coordinators
        .create(
            NewCoordinator::new("c2", vec!["shop".to_owned()]).unwrap(),
            "client:owner",
        )
        .unwrap();
    assert_eq!(
        get(
            &CallerRole::Coordinator(rival.id),
            r#"{"ref":"shop / feat"}"#
        )
        .code,
        "not_found"
    );
}

#[test]
fn a_worker_is_refused_every_tool_and_an_unknown_tool_is_not_found() {
    let w = World::new();
    assert_eq!(
        w.tool(&CallerRole::Worker, "create_session", "{}")
            .unwrap_err()
            .code,
        "worker_create_session"
    );
    assert_eq!(
        w.tool(&CallerRole::Worker, "list_sessions", "{}")
            .unwrap_err()
            .code,
        "not_found"
    );
    assert_eq!(
        w.tool(&w.caller(), "bogus", "{}").unwrap_err().code,
        "not_found"
    );
}

#[test]
fn the_last_lines_of_a_session_are_read_up_to_the_requested_count() {
    let w = World::new();
    w.running_unit();
    *w.dir.output.lock().unwrap() = (1..=4).map(entry).collect();
    let read = |args: &str| {
        json(&w.tool(&w.caller(), "read_session_output", args).unwrap())["output"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["seq"].as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(read(r#"{"ref":"shop / feat","lines":2}"#), [3, 4]);
    assert_eq!(read(r#"{"ref":"shop / feat"}"#), [1, 2, 3, 4]);
    assert_eq!(
        read(r#"{"ref":"shop / feat","lines":0}"#),
        [4],
        "at least one line"
    );
    assert_eq!(w.dir.log()[0], "read_session d1 p-api s1");
}

/// #2902: `lines` counts the lines of text, not entries, and the reply says what it left out.
#[test]
fn a_read_is_cut_to_the_lines_asked_and_says_so() {
    let w = World::new();
    w.running_unit();
    let mut said = entry(1);
    said.text = "a\nb\nc".into();
    let mut last = entry(2);
    last.text = "d\ne".into();
    *w.dir.output.lock().unwrap() = vec![said, last];
    let read = |args: &str| json(&w.tool(&w.caller(), "read_session_output", args).unwrap());

    let cut = read(r#"{"ref":"shop / feat","lines":3}"#);
    assert_eq!(cut["truncated"], true);
    assert_eq!(cut["output"][0]["text"], "c");
    assert_eq!(cut["output"][0]["truncated"], true);
    assert_eq!(cut["output"][1]["text"], "d\ne");

    let whole = read(r#"{"ref":"shop / feat","lines":5}"#);
    assert_eq!(whole["truncated"], false);
    assert_eq!(whole["output"][0]["text"], "a\nb\nc");
}

/// #2902: one reply is bounded however long the entries are, and keeps the newest text.
#[test]
fn a_read_of_long_entries_is_bounded_in_size() {
    let w = World::new();
    w.running_unit();
    let long = |seq: u64| {
        let mut e = entry(seq);
        // Quotes: each one is two bytes in the reply.
        e.text = format!("{}end {seq}", "\"é".repeat(30_000));
        e
    };
    *w.dir.output.lock().unwrap() = (1..=4).map(long).collect();
    let reply = w
        .tool(
            &w.caller(),
            "read_session_output",
            r#"{"ref":"shop / feat","lines":5}"#,
        )
        .unwrap();
    assert!(reply.len() <= 16 * 1024 + 64, "{}", reply.len());
    let reply = json(&reply);
    assert_eq!(reply["truncated"], true);
    let kept = reply["output"].as_array().unwrap();
    assert!(kept.last().unwrap()["text"]
        .as_str()
        .unwrap()
        .ends_with("end 4"));
}

/// #2815: the published schemas name the target `session`, a session id or a unit ref.
#[test]
fn a_session_argument_names_the_unit_by_its_session_id_or_its_ref() {
    let w = World::new();
    w.running_unit();
    *w.dir.output.lock().unwrap() = (1..=2).map(entry).collect();
    for target in ["s1", "shop / feat"] {
        let read = w
            .tool(
                &w.caller(),
                "read_session_output",
                &serde_json::json!({ "session": target }).to_string(),
            )
            .unwrap();
        assert_eq!(
            json(&read)["output"].as_array().unwrap().len(),
            2,
            "{target}"
        );
        w.tool(
            &w.caller(),
            "send_session_input",
            &serde_json::json!({ "session": target, "text": "hi" }).to_string(),
        )
        .unwrap();
    }
    let unknown = w
        .tool(&w.caller(), "read_session_output", r#"{"session":"nope"}"#)
        .unwrap_err();
    assert_eq!(unknown.code, "not_found");
    let none = w
        .tool(&w.caller(), "read_session_output", "{}")
        .unwrap_err();
    assert_eq!(none.code, "invalid_argument");
    assert!(none.message.contains("session"), "{}", none.message);
}

#[test]
fn input_and_a_new_prompt_with_a_model_reach_the_units_session() {
    let w = World::new();
    w.running_unit();
    let sent = json(
        &w.tool(
            &w.caller(),
            "send_session_input",
            r#"{"ref":"shop / feat","text":"hello","model":"ignored"}"#,
        )
        .unwrap(),
    );
    assert_eq!(
        sent,
        serde_json::json!({"ref": "shop / feat", "session": "s1"})
    );
    assert_eq!(
        w.dir.log(),
        ["send_prompt d1 s1 hello"],
        "no model for input"
    );
    w.tool(
        &w.caller(),
        "create_session",
        r#"{"ref":"shop / feat","prompt":"next","model":"sonnet"}"#,
    )
    .unwrap();
    assert_eq!(
        w.dir.log()[1..],
        ["set_model d1 s1 Some(\"sonnet\")", "send_prompt d1 s1 next"]
    );
    let missing = w
        .tool(
            &w.caller(),
            "create_session",
            r#"{"ref":"shop / feat","text":"x"}"#,
        )
        .unwrap_err();
    assert_eq!(missing.message, "prompt must be one non-empty string");
}

#[test]
fn a_directory_failure_in_a_tool_reaches_the_coordinator_without_its_detail() {
    let w = World::new();
    w.running_unit();
    for (op, tool, args) in [
        (
            "read_session",
            "read_session_output",
            r#"{"ref":"shop / feat"}"#,
        ),
        (
            "send_prompt",
            "send_session_input",
            r#"{"ref":"shop / feat","text":"t"}"#,
        ),
        (
            "set_model",
            "create_session",
            r#"{"ref":"shop / feat","prompt":"t","model":"m"}"#,
        ),
        ("end_session", "delete_worktree", r#"{"ref":"shop / feat"}"#),
        (
            "remove_worktree",
            "delete_worktree",
            r#"{"ref":"shop / feat"}"#,
        ),
    ] {
        w.dir.fail.lock().unwrap().clear();
        w.dir.fail(op);
        let error = w.tool(&w.caller(), tool, args).unwrap_err();
        assert_eq!(error.code, "internal", "{op}");
        assert_eq!(error.message, INTERNAL_CAUSE, "{op}");
    }
    let unit = w.units.live_unit(IDENTITY, "feat").unwrap();
    assert!(unit.is_some(), "a failed delete leaves the unit running");
}

/// #3000: a daemon that refuses to end a session gives `delete_worktree` the reason the web
/// client's `end_session` is answered with, which is `ApiError::to_message`; the daemon's sentence,
/// which can name a path, is not passed on, and nothing is removed.
#[test]
fn delete_worktree_refuses_an_end_with_the_reason_the_web_client_is_given() {
    let w = World::new();
    w.running_unit();
    let refused = ApiError::refused("busy", "/srv/work is in use");
    let web = serde_json::to_value(refused.to_message(1)).unwrap();
    *w.dir.end_refusal.lock().unwrap() = Some(refused);
    let agent = w.tool(&w.caller(), "delete_worktree", r#"{"ref":"shop / feat"}"#);
    let agent = agent.unwrap_err();
    assert_eq!(web["reason"], agent.code.as_str(), "{web}");
    assert!(!agent.message.contains("/srv/work"), "{}", agent.message);
    assert_eq!(w.dir.log(), ["end_session d1 s1"]);
    assert!(w.units.live_unit(IDENTITY, "feat").unwrap().is_some());
}

/// #2958: the unit's end is a capacity transition also where it opens no place in a phase.
#[test]
fn delete_worktree_raises_the_capacity_version_and_a_refused_one_does_not() {
    let w = World::new();
    w.running_unit();
    let db = StoreHandle::open_sqlite(w._tmp.path()).unwrap();
    let queue = SqlQueueStore::new(db, TenantId::default());
    let delete = || {
        let args = r#"{"ref":"shop / feat"}"#;
        w.tool_counting(Some(&queue), &w.caller(), "delete_worktree", args)
    };
    w.dir.fail("end_session");
    delete().unwrap_err();
    assert_eq!(queue.capacity_version().unwrap(), 0);
    w.dir.fail.lock().unwrap().clear();
    delete().unwrap();
    assert_eq!(queue.capacity_version().unwrap(), 1);
}

/// #2823: a unit whose session is not there ended, or its machine does not answer now; never "no
/// such unit" while it is listed.
#[test]
fn a_unit_whose_session_is_not_there_says_it_ended_or_is_unreachable() {
    let w = World::new();
    w.running_unit();
    w.dir.snapshot.lock().unwrap().sessions.clear();
    let code = |tool: &str, target: &str| {
        let args = serde_json::json!({"session": target, "text": "go", "prompt": "go"});
        w.tool(&w.caller(), tool, &args.to_string())
            .unwrap_err()
            .code
    };
    let tools = [
        "read_session_output",
        "start_session",
        "send_session_input",
        "create_session",
    ];
    for tool in tools {
        assert_eq!(code(tool, "shop / feat"), "unit_unreachable", "{tool}");
    }
    assert_eq!(code("delete_worktree", "shop / feat"), "unit_unreachable");
    // Lost, and kept `running` for `close_unit` (it reported done).
    *w.lost.lock().unwrap() = ["s1".to_owned()].into();
    for tool in tools {
        assert_eq!(code(tool, "s1"), "unit_ended", "{tool}");
    }
    w.lost.lock().unwrap().clear();
    let unit = w.units.live_unit(IDENTITY, "feat").unwrap().unwrap();
    w.units
        .set_state(&unit.record.id, UnitState::Stopped)
        .unwrap();
    for tool in tools {
        for target in ["shop / feat", "s1"] {
            assert_eq!(code(tool, target), "unit_ended", "{tool} {target}");
        }
    }
    // The session still listed: a unit that ended takes no prompt and no start, by ref or by id.
    w.dir.snapshot.lock().unwrap().sessions = vec![session("s1", "loc1", None)];
    let before = w.dir.log();
    for tool in ["start_session", "send_session_input", "create_session"] {
        for target in ["shop / feat", "s1"] {
            assert_eq!(code(tool, target), "unit_ended", "{tool} {target}");
        }
    }
    assert_eq!(w.dir.log(), before, "nothing reached the daemon");
    w.dir.snapshot.lock().unwrap().sessions.clear();
    // A delete by ref reaches live units only.
    assert_eq!(code("delete_worktree", "shop / feat"), "not_found");
    let row = w.tool(&w.caller(), "get_session", r#"{"ref":"shop / feat"}"#);
    assert_eq!(json(&row.unwrap())["state"], "stopped");
    w.units
        .start_unit(
            NewUnit::new(IDENTITY, "bare", "d1")
                .unwrap()
                .for_coordinator(w.coordinator.clone()),
        )
        .unwrap();
    assert_eq!(code("delete_worktree", "shop / bare"), "not_found");
}

/// #2823: the start goes to the worker's daemon whatever the list shows of it, and the answer is
/// what the session is afterwards, never `running` for one that is not.
#[test]
fn starting_a_workers_session_starts_it_on_its_daemon_and_answers_what_it_is_then() {
    use micold_core::platform::client_api::messages::SessionState;
    let w = World::new();
    w.running_unit();
    let start = || w.tool(&w.caller(), "start_session", r#"{"session":"s1"}"#);
    for (listed, lifecycle) in [
        (SessionState::Idle, "running"),
        (SessionState::Idle, "interrupted_resumable"),
        (SessionState::Stopped, "running"),
        (SessionState::Error, "failed"),
    ] {
        w.dir.snapshot.lock().unwrap().sessions[0].state = listed;
        *w.dir.lifecycle.lock().unwrap() = lifecycle;
        assert_eq!(json(&start().unwrap())["lifecycle"], lifecycle);
        assert_eq!(w.dir.log().last().unwrap(), "start_session d1 s1");
    }
    w.dir.fail("start_session");
    assert_eq!(start().unwrap_err().code, "internal");
}

#[test]
fn deleting_a_worktree_ends_its_session_removes_the_worktree_and_stops_the_unit() {
    let w = World::new();
    w.running_unit();
    let out = json(
        &w.tool(&w.caller(), "delete_worktree", r#"{"ref":"shop / feat"}"#)
            .unwrap(),
    );
    assert_eq!(
        out,
        serde_json::json!({"ref": "shop / feat", "deleted": true})
    );
    assert_eq!(
        w.dir.log(),
        ["end_session d1 s1", "remove_worktree d1 p-api loc1"]
    );
    assert!(w.units.live_unit(IDENTITY, "feat").unwrap().is_none());
    let listed = json(&w.tool(&w.caller(), "list_sessions", "{}").unwrap());
    assert_eq!(listed["sessions"], serde_json::json!([]));
    let stopped = w.units.units().unwrap();
    assert_eq!(stopped[0].record.state, UnitState::Stopped);
}

#[test]
fn deleting_a_workspace_unit_removes_each_of_its_worktrees() {
    let w = World::new();
    w.units
        .start_unit(
            NewUnit::new(IDENTITY, "ws", "d1")
                .unwrap()
                .for_coordinator(w.coordinator.clone())
                .with_session("s1")
                .with_workspace(UnitWorkspace {
                    repositories: vec!["api".to_owned(), "web".to_owned()],
                    harness: Some("api".to_owned()),
                    sources: vec![
                        ("api".to_owned(), "loc-a".to_owned()),
                        ("web".to_owned(), "loc-w".to_owned()),
                        ("gone".to_owned(), "loc-gone".to_owned()),
                    ],
                }),
        )
        .unwrap();
    let location = |id: &str, project: &str| Location {
        id: id.to_owned(),
        project_id: project.to_owned(),
        name: id.to_owned(),
        branch: "ws".to_owned(),
        is_default: false,
        status: Default::default(),
        parent_id: None,
    };
    {
        let mut snapshot = w.dir.snapshot.lock().unwrap();
        snapshot.sessions = vec![session("s1", "root", None)];
        snapshot.locations = vec![
            location("root", "p-ws"),
            location("loc-a", "p-api"),
            location("loc-w", "p-web"),
        ];
    }
    w.tool(&w.caller(), "delete_worktree", r#"{"ref":"shop / ws"}"#)
        .unwrap();
    assert_eq!(
        w.dir.log(),
        [
            "end_session d1 s1",
            "remove_worktree d1 p-api loc-a",
            "remove_worktree d1 p-web loc-w"
        ],
        "a source the directory no longer lists is skipped"
    );
}

/// #2811 FR-004: per value, what the call names wins over the coordinator's worker default.
#[test]
fn a_worker_starts_on_the_default_for_what_its_call_does_not_name() {
    let w = World::new();
    let wire = CoordinatorChoicesWire {
        worker_model: Some("sonnet".to_owned()),
        worker_effort: Some("low".to_owned()),
        ..Default::default()
    };
    let choices = CoordinatorChoices::parse(&wire).unwrap();
    w.coordinators.set_choices(&w.coordinator, choices).unwrap();
    w.create(
        &w.caller(),
        r#"{"project":"shop","branch":"feat","model":"opus"}"#,
        vec![web(), api()],
    )
    .unwrap();
    let asks = w.dir.asks.lock().unwrap();
    let (model, effort) = asks[0].picks.to_stored();
    assert_eq!(model.as_deref(), Some("opus"));
    assert_eq!(effort.as_deref(), Some("low"));
}

/// #2992 FR-005: Settings' default is the last level before the CLI's own; a session that takes no
/// model takes none, and the effort is never touched.
#[test]
fn default_models_are_what_neither_the_call_nor_the_coordinator_names() {
    let on = |choices: CoordinatorChoicesWire, more: &str| {
        let mut w = World::new();
        w.worker_model = SessionPicks::stored(Some("haiku".to_owned()), None).model;
        let choices = CoordinatorChoices::parse(&choices).unwrap();
        w.coordinators.set_choices(&w.coordinator, choices).unwrap();
        let args = format!(r#"{{"project":"shop","branch":"feat"{more}}}"#);
        w.create(&w.caller(), &args, vec![web(), api()]).unwrap();
        let asks = w.dir.asks.lock().unwrap();
        let (model, effort) = asks[0].picks.to_stored();
        format!(
            "{} {}",
            model.unwrap_or_default(),
            effort.unwrap_or_default()
        )
    };
    let own = |model: Option<&str>| CoordinatorChoicesWire {
        worker_model: model.map(str::to_owned),
        worker_effort: Some("low".to_owned()),
        ..Default::default()
    };
    assert_eq!(on(own(None), ""), "haiku low");
    assert_eq!(on(own(Some("sonnet")), ""), "sonnet low");
    assert_eq!(on(own(None), r#","model":"opus""#), "opus low");
    assert_eq!(on(own(None), r#","model":"default""#), " low");
    assert_eq!(on(own(None), r#","structured":false"#), " ");
}

/// #2811 US2.2: an effort named for an existing worker's session is applied, not dropped.
#[test]
fn a_new_prompt_with_an_effort_reaches_the_units_session() {
    let w = World::new();
    w.running_unit();
    w.tool(
        &w.caller(),
        "create_session",
        r#"{"ref":"shop / feat","prompt":"next","effort":"high"}"#,
    )
    .unwrap();
    assert_eq!(
        w.dir.log(),
        ["set_effort d1 s1 Some(\"high\")", "send_prompt d1 s1 next"]
    );
}
