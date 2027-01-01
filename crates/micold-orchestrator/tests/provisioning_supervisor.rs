//! The `Supervisor` against a `FakeProvisioner` (#1957, T016): one run per daemon, a failure in one
//! daemon touches no other, restart handling, cancel and rollback from the ledger.

#[path = "orchestrator/store_support.rs"]
mod store_support;

use std::sync::Arc;
use std::time::Duration;

use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::fleet::daemon_instance::{DaemonInstanceStatus, Phase};
use micold_core::fleet::provisioning::{
    FailureCause, FailureRecord, KindSettings, KubernetesSettings, ProvisionFailure, ProvisionKind,
    ProvisionState, StateKind, Step, TransitionError,
};
use micold_core::fleet::record::TenantId;
use micold_orchestrator::fleet::listener::lease::MemoryLease;
use micold_orchestrator::fleet::provisioned_store::{
    AttemptRow, Desired, MadeFor, ProvisionedRow, SqlProvisionedStore,
};
use micold_orchestrator::fleet::provisioning::audit::BY_ITSELF;
use micold_orchestrator::fleet::provisioning::crd::{CrdBounds, CrdProvisioner};
use micold_orchestrator::fleet::provisioning::fake_instances::FakeInstances;
use micold_orchestrator::fleet::provisioning::{
    Behavior, CreatedResource, FakeMinter, FakeProvisioner, LinkOutcome, LinkOutcomeSink,
    Provisioner, Refusal, Supervisor, TargetState,
};
use store_support::SqliteBackend;
use tokio::sync::Semaphore;

/// The store blocks on its own runtime, so the tests are not async: a runtime they enter only to
/// call the supervisor, and the store read from the test thread.
struct Rig {
    rt: tokio::runtime::Runtime,
    _db: SqliteBackend,
    store: Arc<SqlProvisionedStore>,
    fake: Arc<FakeProvisioner>,
    minter: Arc<FakeMinter>,
    links: Arc<LinkOutcomeSink>,
    supervisor: Supervisor,
}

fn settings() -> KindSettings {
    KindSettings::Kubernetes(KubernetesSettings {
        image: "registry.example/daemon:1".to_owned(),
        storage_size: "10Gi".to_owned(),
        storage_class: None,
        cpu_milli: 1000,
        cpu_limit_milli: None,
        memory_bytes: 1 << 30,
        memory_limit_bytes: None,
        allowed_secrets: Vec::new(),
        project_repo: None,
    })
}

fn rig() -> Rig {
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    Rig {
        fake: fake.clone(),
        ..rig_with(fake)
    }
}

/// A rig whose supervisor drives `provisioner`; its `fake` is not used.
fn rig_with(provisioner: Arc<dyn Provisioner>) -> Rig {
    let db = SqliteBackend::new();
    let store = Arc::new(SqlProvisionedStore::new(db.handle(), TenantId::default()));
    let fake = FakeProvisioner::new(ProvisionKind::Kubernetes);
    let minter = FakeMinter::new();
    let links = Arc::new(LinkOutcomeSink::new());
    let supervisor = Supervisor::new(
        Arc::clone(&store),
        vec![provisioner],
        minter.clone(),
        Arc::clone(&links),
        Arc::new(|| 1_000),
    );
    Rig {
        rt: tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap(),
        _db: db,
        store,
        fake,
        minter,
        links,
        supervisor,
    }
}

fn row(id: &str, state: ProvisionState, attempt: u64) -> ProvisionedRow {
    ProvisionedRow {
        made_for: MadeFor::Owner,
        id: id.to_owned(),
        name: format!("daemon {id}"),
        kind: ProvisionKind::Kubernetes,
        settings: settings(),
        desired: match state {
            ProvisionState::Starting { .. } => Desired::Running,
            _ => Desired::Stopped,
        },
        state,
        attempt,
        failure: None,
        target_ref: None,
        created_by: "owner".to_owned(),
        created_at: 10,
        updated_at: 10,
    }
}

impl Rig {
    fn add(&self, id: &str, state: ProvisionState, attempt: u64) {
        self.store.insert(&row(id, state, attempt)).unwrap();
    }

    fn state(&self, id: &str) -> ProvisionState {
        self.store.get(id).unwrap().unwrap().state
    }

    fn failure(&self, id: &str) -> FailureRecord {
        match self.state(id) {
            ProvisionState::Failed { failure } => failure,
            other => panic!("{id} is {other:?}"),
        }
    }

    fn block<T>(&self, fut: impl std::future::Future<Output = T>) -> T {
        self.rt.block_on(fut)
    }

    fn start(&self, id: &str) -> Result<u64, Refusal> {
        self.block(self.supervisor.start(id))
    }

    fn idle(&self, id: &str) {
        self.block(self.supervisor.idle(id));
    }

    fn run(&self, id: &str) {
        self.start(id).unwrap();
        self.idle(id);
    }
}

fn pod() -> CreatedResource {
    CreatedResource {
        kind: "pod".into(),
        name: "pod-d1".into(),
    }
}

#[test]
fn a_start_runs_to_running_and_records_its_attempt() {
    let rig = rig();
    rig.add("d1", ProvisionState::Stopped, 0);
    assert_eq!(rig.start("d1"), Ok(1));
    rig.idle("d1");
    assert_eq!(rig.state("d1"), ProvisionState::Running);
    let stored = rig.store.get("d1").unwrap().unwrap();
    assert_eq!(stored.target_ref.as_deref(), Some("pod-d1"));
    assert_eq!(stored.desired, Desired::Running);
    let attempts = rig.store.attempts("d1").unwrap();
    assert_eq!(
        (attempts[0].attempt, attempts[0].outcome.as_str()),
        (1, "ok")
    );
    assert!(attempts[0].steps.contains("create_pod"));
    assert_eq!(rig.fake.start_count(), 1);
}

#[test]
fn concurrent_starts_give_one_run() {
    let rig = rig();
    rig.add("d1", ProvisionState::Stopped, 0);
    let gate = Arc::new(Semaphore::new(0));
    rig.fake.default_behavior(Behavior::Gate(Arc::clone(&gate)));
    let (a, b) =
        rig.block(async { tokio::join!(rig.supervisor.start("d1"), rig.supervisor.start("d1")) });
    let mut results = [a, b];
    results.sort_by_key(Result::is_err);
    assert_eq!(results, [Ok(1), Err(Refusal::Busy)]);
    gate.add_permits(1);
    rig.idle("d1");
    assert_eq!(rig.fake.start_count(), 1);
    assert_eq!(rig.state("d1"), ProvisionState::Running);
}

/// #2915: the next orchestrator finds the row as the stopped one left it, and nothing of the
/// stopped one writes to it or makes an instance after that.
#[test]
fn a_start_ends_with_its_orchestrator_and_writes_nothing_after_it() {
    let instances = Arc::new(FakeInstances::new());
    let bounds = CrdBounds {
        poll: Duration::from_millis(5),
        ..CrdBounds::default()
    };
    let rig = rig_with(Arc::new(CrdProvisioner::new(
        instances.clone(),
        Arc::new(MemoryLease::default()),
        "default",
        bounds,
        Arc::new(|| 1_000),
    )));
    let serving = rig.supervisor.serving_guard();
    rig.add("d1", ProvisionState::Stopped, 0);
    rig.start("d1").unwrap();
    let name = instance_name("d1");
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while instances.instance(&name).is_none() {
        assert!(std::time::Instant::now() < deadline, "no instance");
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(serving);
    // At once, not when the start is given up.
    let ended =
        async { tokio::time::timeout(Duration::from_secs(10), rig.supervisor.ended()).await };
    rig.block(ended).expect("the start ends");
    // What the next orchestrator makes of it while the pod of the instance comes up.
    rig.store
        .set_state("d1", &ProvisionState::Running, None, 1_000)
        .unwrap();
    instances.set_status(&name, DaemonInstanceStatus::new(Phase::Starting));
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(rig.state("d1"), ProvisionState::Running);
}

#[test]
fn a_start_of_a_running_daemon_or_an_unknown_one_is_refused() {
    let rig = rig();
    rig.add("d1", ProvisionState::Running, 1);
    assert_eq!(
        rig.start("d1"),
        Err(Refusal::NotAllowed(TransitionError::NotAllowed {
            from: StateKind::Running,
            to: StateKind::Starting
        }))
    );
    assert_eq!(rig.start("nope"), Err(Refusal::Unknown));
    assert_eq!(rig.fake.start_count(), 0);
}

#[test]
fn a_failure_or_a_panic_in_one_daemon_touches_no_other() {
    let rig = rig();
    for id in ["d1", "d2", "d3"] {
        rig.add(id, ProvisionState::Stopped, 0);
    }
    rig.fake.behavior_for(
        "d1",
        Behavior::Fail(ProvisionFailure::new(
            Step::CreatePod,
            FailureCause::QuotaExceeded,
        )),
    );
    rig.fake.behavior_for("d3", Behavior::Panic);
    for id in ["d1", "d2", "d3"] {
        rig.start(id).unwrap();
    }
    for id in ["d1", "d2", "d3"] {
        rig.idle(id);
    }
    let failure = rig.failure("d1");
    assert_eq!(
        (failure.step, failure.cause.as_str()),
        (Step::CreatePod, "quota_exceeded")
    );
    assert_eq!(rig.state("d2"), ProvisionState::Running);
    assert_eq!(rig.failure("d3").cause, "internal");
    // The failed daemons rolled back what they created and revoked their token; d2 did neither.
    assert_eq!(rig.minter.revoked().len(), 2);
    assert!(!rig.minter.revoked().contains(&"d2".to_owned()));
}

#[test]
fn a_failed_start_rolls_back_from_the_ledger_and_can_be_started_again() {
    let rig = rig();
    rig.add("d1", ProvisionState::Stopped, 0);
    rig.fake
        .default_behavior(Behavior::Fail(ProvisionFailure::new(
            Step::CreatePod,
            FailureCause::CloneFailed,
        )));
    rig.run("d1");
    assert_eq!(rig.fake.rollbacks(), vec![vec![pod()]]);
    let attempt = &rig.store.attempts("d1").unwrap()[0];
    assert_eq!(attempt.outcome, "failed");
    assert_eq!(attempt.created_resources, "[]");
    assert_eq!(rig.failure("d1").step, Step::CreatePod);
    rig.fake.default_behavior(Behavior::Succeed);
    assert_eq!(rig.start("d1"), Ok(2));
    rig.idle("d1");
    assert_eq!(rig.state("d1"), ProvisionState::Running);
}

#[test]
fn a_listener_not_running_failure_uses_up_no_attempt() {
    // #2689 FR-009: with the listener down the start fails, but the next start reuses the attempt.
    let rig = rig();
    rig.add("d1", ProvisionState::Stopped, 0);
    rig.fake
        .default_behavior(Behavior::Fail(ProvisionFailure::new(
            Step::CreatePod,
            FailureCause::ListenerNotRunning,
        )));
    rig.run("d1");
    assert_eq!(rig.failure("d1").cause, "listener_not_running");
    assert_eq!(rig.store.get("d1").unwrap().unwrap().attempt, 0);
    rig.fake.default_behavior(Behavior::Succeed);
    assert_eq!(rig.start("d1"), Ok(1));
    rig.idle("d1");
    assert_eq!(rig.state("d1"), ProvisionState::Running);
}

/// #2915: the instance of a start that failed for want of a listener stays and is resumed, so the
/// link of its daemon in between is the next start's. After any other failure the daemon is made anew.
#[test]
fn a_link_after_a_listener_not_running_failure_is_the_next_starts() {
    for (cause, counts) in [
        (FailureCause::ListenerNotRunning, true),
        (FailureCause::LinkTimeout, false),
    ] {
        let rig = rig();
        rig.add("d1", ProvisionState::Stopped, 0);
        rig.fake
            .default_behavior(Behavior::Fail(ProvisionFailure::new(
                Step::CreatePod,
                cause.clone(),
            )));
        rig.run("d1");
        assert!(!rig.links.report("d1", LinkOutcome::Accepted));
        rig.fake.default_behavior(Behavior::Succeed);
        rig.run("d1");
        let bound = std::time::Duration::from_millis(50);
        let cancel = micold_core::platform::cancel::CancelToken::new();
        let linked = rig.block(async { rig.links.expect("d1").wait(bound, &cancel).await });
        assert_eq!(linked.is_ok(), counts, "{cause:?}");
    }
}

fn failing(cause: FailureCause) -> Behavior {
    Behavior::Fail(ProvisionFailure::new(Step::CreatePod, cause))
}

impl Rig {
    /// The orchestrator starts `id` by itself, to its end.
    fn by_itself(&self, id: &str) {
        self.block(self.supervisor.start_by_itself(id)).unwrap();
        self.idle(id);
    }

    /// What was asked of the target of `id` after its last start.
    fn after_the_start(&self, id: &str) -> Vec<String> {
        let calls = self.fake.calls();
        let start = format!("start {id}");
        let last = calls.iter().rposition(|c| *c == start).expect("a start");
        calls[last + 1..].to_vec()
    }

    /// Resolves once a start of `id` made its pod and waits.
    fn waits(&self, id: &str) {
        let pod = format!("pod-{id}");
        eventually(|| {
            let attempts = self.store.attempts(id).unwrap();
            attempts[0].created_resources.contains(&pod)
        });
    }

    fn desired(&self, id: &str) -> Desired {
        self.store.get(id).unwrap().unwrap().desired
    }
}

fn eventually(done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("it never came to it");
}

/// #3074 T006 (FR-027): the volume of a daemon that enrolled survives every end of a start that the
/// orchestrator makes; one that never enrolled has nothing to keep.
#[test]
fn a_failed_start_by_itself_removes_only_a_daemon_that_never_enrolled() {
    for cause in [
        FailureCause::LinkTimeout,
        FailureCause::ImagePull,
        FailureCause::Internal,
    ] {
        let rig = rig();
        rig.fake.default_behavior(failing(cause.clone()));
        rig.add("new", ProvisionState::Stopped, 0);
        rig.add("old", ProvisionState::Stopped, 0);
        rig.minter.has_enrolled("old");
        rig.by_itself("new");
        assert_eq!(rig.after_the_start("new"), ["remove new"], "{cause:?}");
        rig.by_itself("old");
        assert_eq!(rig.after_the_start("old"), [""; 0], "{cause:?}");
        assert_eq!(rig.minter.revoked(), ["new", "old"]);
        assert_eq!(rig.desired("old"), Desired::Running, "it is still wanted");
    }
    // The listener resumes the instance when it is back.
    let rig = rig();
    rig.fake
        .default_behavior(failing(FailureCause::ListenerNotRunning));
    rig.add("new", ProvisionState::Stopped, 0);
    rig.by_itself("new");
    assert_eq!(rig.after_the_start("new"), [""; 0]);
}

/// #3074 T006 (FR-009, FR-027): a person stops the start that the orchestrator made.
#[test]
fn a_start_by_itself_that_a_person_stops_is_stopped_or_removed() {
    let rig = rig();
    rig.fake.default_behavior(Behavior::WaitForCancel);
    rig.minter.has_enrolled("old");
    for (id, then) in [("old", "stop old"), ("new", "remove new")] {
        rig.add(id, ProvisionState::Stopped, 0);
        rig.block(rig.supervisor.start_by_itself(id)).unwrap();
        rig.waits(id);
        rig.block(rig.supervisor.stop(id)).unwrap();
        rig.idle(id);
        assert_eq!(rig.after_the_start(id), [then]);
        assert_eq!(rig.failure(id).cause, "cancelled");
        assert_eq!(rig.desired(id), Desired::Stopped);
    }
}

/// #3074 T006 (FR-012, FR-027): the orchestrator restarts in the middle of its start.
#[test]
fn a_start_cut_off_by_a_restart_touches_no_target() {
    let rig = rig();
    let starting = ProvisionState::Starting {
        step: Step::AwaitLink,
        since: 900,
        waiting: None,
    };
    rig.add("d1", starting, 1);
    rig.minter.has_enrolled("d1");
    rig.block(rig.supervisor.restore()).unwrap();
    assert_eq!(rig.failure("d1").cause, "interrupted");
    rig.by_itself("d1");
    assert_eq!(rig.state("d1"), ProvisionState::Running);
    assert_eq!(rig.fake.calls(), ["start d1"]);
}

/// #3074 T006 (FR-015): the client keeps showing why while the next try runs.
#[test]
fn the_last_failure_stays_on_the_row_while_the_orchestrator_tries_again() {
    let rig = rig();
    rig.add("d1", ProvisionState::Stopped, 0);
    rig.minter.has_enrolled("d1");
    let refused = ProvisionFailure::new(Step::AwaitPod, FailureCause::Internal);
    let words = "looking\nthe template is full\n";
    rig.fake
        .default_behavior(Behavior::Fail(refused.with_output(words)));
    rig.by_itself("d1");
    let shown = |rig: &Rig| rig.store.get("d1").unwrap().unwrap().failure;
    let why = shown(&rig).expect("it failed");
    assert!(
        why.reason.ends_with(": the template is full"),
        "{}",
        why.reason
    );
    rig.fake.default_behavior(Behavior::WaitForCancel);
    rig.block(rig.supervisor.start_by_itself("d1")).unwrap();
    rig.waits("d1");
    assert_eq!(rig.state("d1").kind(), StateKind::Starting);
    assert_eq!(shown(&rig), Some(why));
    rig.supervisor.cancel("d1");
    rig.idle("d1");
    rig.start("d1").unwrap();
    rig.waits("d1");
    assert_eq!(shown(&rig), None, "a person's start clears it");
    rig.supervisor.cancel("d1");
    rig.idle("d1");
    rig.fake.default_behavior(Behavior::Succeed);
    rig.by_itself("d1");
    assert_eq!(shown(&rig), None, "it runs");
}

/// #3074 T007 (FR-009): what a person stopped is told from what failed.
#[test]
fn a_failed_stop_and_a_start_that_fails_as_it_is_cancelled_say_that_a_person_stopped_it() {
    let rig = rig();
    rig.add("d1", ProvisionState::Running, 1);
    let gate = Arc::new(Semaphore::new(0));
    gate.close();
    rig.fake.gate_stop(gate);
    rig.block(rig.supervisor.stop("d1")).unwrap();
    rig.idle("d1");
    assert_eq!(rig.failure("d1").cause, "stop_failed");

    rig.add("d2", ProvisionState::Stopped, 0);
    rig.fake
        .default_behavior(Behavior::FailOnCancel(ProvisionFailure::new(
            Step::CreatePod,
            FailureCause::QuotaExceeded,
        )));
    rig.start("d2").unwrap();
    rig.waits("d2");
    rig.block(rig.supervisor.stop("d2")).unwrap();
    rig.idle("d2");
    assert_eq!(rig.failure("d2").cause, "cancelled");
}

/// #3074 (FR-009): the stop comes while what a person's failed start made is deleted.
#[test]
fn a_stop_while_a_failed_start_is_rolled_back_says_that_a_person_stopped_it() {
    let rig = rig();
    rig.add("d1", ProvisionState::Stopped, 0);
    rig.fake.default_behavior(failing(FailureCause::ImagePull));
    let gate = Arc::new(Semaphore::new(0));
    rig.fake.gate_rollback(Arc::clone(&gate));
    rig.start("d1").unwrap();
    eventually(|| !rig.fake.rollbacks().is_empty());
    rig.block(rig.supervisor.stop("d1")).unwrap();
    gate.add_permits(1);
    rig.idle("d1");
    assert_eq!(rig.failure("d1").cause, "cancelled");
    assert_eq!(rig.desired("d1"), Desired::Stopped);
    assert_eq!(rig.store.attempts("d1").unwrap()[0].outcome, "cancelled");
}

/// #3074 (research R7): nothing runs on another volume, whether the start or the listener's endpoint
/// says that it is one. The volume stays.
#[test]
fn a_start_by_itself_of_a_daemon_whose_volume_is_lost_leaves_no_pod() {
    let rig = rig();
    for id in ["d1", "d2"] {
        rig.add(id, ProvisionState::Stopped, 0);
        rig.minter.has_enrolled(id);
    }
    rig.fake
        .default_behavior(failing(FailureCause::VolumeReplaced));
    rig.by_itself("d1");
    assert_eq!(rig.after_the_start("d1"), ["stop d1"]);

    rig.fake.default_behavior(Behavior::AwaitLink);
    rig.block(rig.supervisor.start_by_itself("d2")).unwrap();
    rig.waits("d2");
    rig.store
        .set_state("d2", &failed_of("volume_replaced"), None, 1_000)
        .unwrap();
    rig.idle("d2");
    assert_eq!(rig.after_the_start("d2"), ["stop d2"]);
    assert_eq!(rig.failure("d2").cause, "volume_replaced");
}

fn failed_of(cause: &str) -> ProvisionState {
    ProvisionState::Failed {
        failure: FailureRecord {
            step: Step::AwaitLink,
            cause: cause.to_owned(),
            reason: String::new(),
            elapsed_ms: 0,
        },
    }
}

/// #3074 T007 (FR-013): a daemon that links runs, whatever its last start came to.
#[test]
fn a_users_daemon_that_links_is_running_also_after_a_failed_start() {
    let rig = rig();
    for cause in ["link_refused", "link_timeout", "stop_failed", "interrupted"] {
        rig.add(cause, failed_of(cause), 1);
        rig.block(rig.supervisor.linked(cause));
        assert_eq!(rig.state(cause), ProvisionState::Running, "{cause}");
        assert_eq!(rig.desired(cause), Desired::Running, "{cause}");
    }
    rig.add("held", failed_of("cancelled"), 1);
    rig.block(rig.supervisor.linked("held"));
    assert_eq!(rig.failure("held").cause, "cancelled");
    for (id, made_for) in [
        ("coordinator", MadeFor::Coordinator),
        (
            "worker",
            MadeFor::Worker {
                coordinator: "c1".to_owned(),
            },
        ),
    ] {
        let theirs = ProvisionedRow {
            made_for,
            ..row(id, failed_of("link_timeout"), 1)
        };
        rig.store.insert(&theirs).unwrap();
        rig.block(rig.supervisor.linked(id));
        assert_eq!(rig.failure(id).cause, "link_timeout", "{id}");
    }
}

/// #3074 T007 (FR-013): the link comes between the look and the start, or as the start is closed.
#[test]
fn a_link_around_the_next_try_is_not_lost() {
    let rig = rig();
    rig.add("d1", failed_of("link_timeout"), 1);
    rig.minter.has_enrolled("d1");
    assert!(!rig.links.report("d1", LinkOutcome::Accepted));
    rig.fake.default_behavior(Behavior::AwaitLink);
    rig.by_itself("d1");
    assert_eq!(rig.state("d1"), ProvisionState::Running, "just before");

    rig.add("d2", ProvisionState::Stopped, 0);
    rig.minter.has_enrolled("d2");
    rig.fake
        .default_behavior(failing(FailureCause::LinkTimeout));
    let gate = Arc::new(Semaphore::new(0));
    rig.minter.gate_revoke(Arc::clone(&gate));
    rig.block(rig.supervisor.start_by_itself("d2")).unwrap();
    eventually(|| rig.state("d2").kind() == StateKind::Failed);
    assert!(rig.supervisor.is_busy("d2"), "the start is being closed");
    assert!(!rig.links.report("d2", LinkOutcome::Accepted));
    rig.block(rig.supervisor.linked("d2"));
    assert_eq!(rig.state("d2").kind(), StateKind::Failed, "turned away");
    gate.add_permits(1);
    eventually(|| rig.state("d2") == ProvisionState::Running);
}

/// #3074 (FR-013): the daemon of a start that a person made and that was undone may dial once more
/// while its pod goes. Nothing is behind that link: the row does not run, and the next start waits
/// for its own daemon.
#[test]
fn a_link_after_a_persons_failed_start_was_undone_counts_for_nothing() {
    let rig = rig();
    rig.add("d1", ProvisionState::Stopped, 0);
    rig.minter.has_enrolled("d1");
    rig.fake
        .default_behavior(failing(FailureCause::LinkTimeout));
    rig.run("d1");
    rig.fake.target_of("d1", TargetState::Absent);
    assert!(!rig.links.report("d1", LinkOutcome::Accepted));
    rig.block(rig.supervisor.linked("d1"));
    assert_eq!(rig.failure("d1").cause, "link_timeout");

    assert!(!rig.links.report("d1", LinkOutcome::Accepted));
    rig.fake.default_behavior(Behavior::AwaitLink);
    rig.by_itself("d1");
    assert_eq!(rig.failure("d1").cause, "link_timeout");
}

/// #3074 (FR-009): with the listener down a start uses up no attempt, but a daemon that the
/// orchestrator made has been tried: once a person stops it, it is not taken for one never started.
#[test]
fn a_daemon_the_orchestrator_made_keeps_its_first_attempt() {
    let rig = rig();
    let made = ProvisionedRow {
        created_by: BY_ITSELF.to_owned(),
        ..row("d1", ProvisionState::Stopped, 0)
    };
    rig.store.insert(&made).unwrap();
    rig.fake
        .default_behavior(failing(FailureCause::ListenerNotRunning));
    let attempt = |rig: &Rig| rig.store.get("d1").unwrap().unwrap().attempt;
    for _ in 0..2 {
        rig.by_itself("d1");
        assert_eq!(attempt(&rig), 1);
    }
    rig.block(rig.supervisor.linked("d1"));
    rig.block(rig.supervisor.stop("d1")).unwrap();
    rig.idle("d1");
    assert_eq!(rig.state("d1"), ProvisionState::Stopped);
    assert_eq!(attempt(&rig), 1);
}

/// #3074 (FR-009): the orchestrator ends between a person's stop of a start and what the start makes
/// of it. The next one carries the stop out.
#[test]
fn a_stop_of_a_start_survives_a_restart() {
    let rig = rig();
    rig.add("d1", ProvisionState::Stopped, 0);
    let serving = rig.supervisor.serving_guard();
    // It does not look at the cancel.
    let gate = Arc::new(Semaphore::new(0));
    rig.fake.default_behavior(Behavior::Gate(gate));
    rig.start("d1").unwrap();
    rig.waits("d1");
    rig.block(rig.supervisor.stop("d1")).unwrap();
    drop(serving);
    rig.block(rig.supervisor.ended());
    assert_eq!(rig.state("d1").kind(), StateKind::Starting);

    let next = Supervisor::new(
        Arc::clone(&rig.store),
        vec![rig.fake.clone()],
        rig.minter.clone(),
        Arc::clone(&rig.links),
        Arc::new(|| 1_000),
    );
    rig.block(next.restore()).unwrap();
    rig.block(next.idle("d1"));
    assert_eq!(rig.state("d1"), ProvisionState::Stopped);
    assert_eq!(rig.desired("d1"), Desired::Stopped);
    assert_eq!(rig.fake.calls(), ["start d1", "stop d1"]);
    assert_eq!(rig.store.attempts("d1").unwrap()[0].outcome, "cancelled");
}

/// #3074 T007 (research R7): the listener's endpoint says that the volume is another one, while a
/// start waits for the daemon that can never come.
#[test]
fn a_failed_start_leaves_a_lost_volume_on_the_row() {
    let rig = rig();
    rig.add("d1", ProvisionState::Stopped, 0);
    rig.minter.has_enrolled("d1");
    rig.fake
        .default_behavior(Behavior::FailOnCancel(ProvisionFailure::new(
            Step::AwaitLink,
            FailureCause::LinkTimeout,
        )));
    for by_itself in [true, false] {
        if by_itself {
            rig.block(rig.supervisor.start_by_itself("d1")).unwrap();
        } else {
            rig.start("d1").unwrap();
        }
        rig.waits("d1");
        rig.store
            .set_state("d1", &failed_of("volume_replaced"), None, 1_000)
            .unwrap();
        rig.supervisor.cancel("d1");
        rig.idle("d1");
        assert_eq!(rig.failure("d1").cause, "volume_replaced", "{by_itself}");
    }
}

#[test]
fn what_a_rollback_cannot_delete_stays_in_the_ledger_and_the_failure() {
    let rig = rig();
    rig.add("d1", ProvisionState::Stopped, 0);
    rig.fake
        .default_behavior(Behavior::Fail(ProvisionFailure::new(
            Step::CreatePod,
            FailureCause::CloneFailed,
        )));
    rig.fake.rollback_leaves(vec!["pod-d1".into()]);
    rig.run("d1");
    assert!(rig.failure("d1").reason.contains("pod-d1"));
    let kept = &rig.store.attempts("d1").unwrap()[0].created_resources;
    assert!(kept.contains("pod-d1"), "{kept}");
}

#[test]
fn a_cancel_stops_the_start_and_rolls_back() {
    let rig = rig();
    rig.add("d1", ProvisionState::Stopped, 0);
    rig.fake.default_behavior(Behavior::WaitForCancel);
    rig.start("d1").unwrap();
    // The start is waiting once its ledger entry is on the row.
    for _ in 0..400 {
        let kept = &rig.store.attempts("d1").unwrap()[0].created_resources;
        if kept.contains("pod-d1") {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(rig.supervisor.cancel("d1"));
    rig.idle("d1");
    assert_eq!(rig.failure("d1").cause, "cancelled");
    assert_eq!(rig.fake.rollbacks(), vec![vec![pod()]]);
    assert_eq!(rig.store.attempts("d1").unwrap()[0].outcome, "cancelled");
    assert_eq!(rig.minter.revoked(), ["d1"]);
    assert!(!rig.supervisor.cancel("d1"), "nothing left to cancel");
}

#[test]
fn restore_fails_a_start_under_way_and_leaves_a_running_daemon_alone() {
    let rig = rig();
    rig.add(
        "s1",
        ProvisionState::Starting {
            step: Step::AwaitPod,
            since: 900,
            waiting: None,
        },
        1,
    );
    rig.store
        .save_attempt(
            "s1",
            &AttemptRow {
                attempt: 1,
                started_at: 900,
                finished_at: None,
                steps: "[]".into(),
                output_tail: String::new(),
                created_resources: r#"[{"kind":"pod","name":"pod-s1"}]"#.into(),
                outcome: "running".into(),
            },
        )
        .unwrap();
    rig.add("r1", ProvisionState::Running, 1);
    rig.block(rig.supervisor.restore()).unwrap();
    let failure = rig.failure("s1");
    assert_eq!(
        (failure.step, failure.cause.as_str()),
        (Step::AwaitPod, "interrupted")
    );
    assert_eq!(failure.elapsed_ms, 100_000);
    let attempt = &rig.store.attempts("s1").unwrap()[0];
    assert_eq!(attempt.outcome, "interrupted");
    assert!(
        attempt.created_resources.contains("pod-s1"),
        "ledger intact"
    );
    assert_eq!(rig.state("r1"), ProvisionState::Running);
    assert!(rig.fake.calls().is_empty(), "no target was touched");
}

/// BUG-2829: on start the instances of running daemons are made again under their ids, waiting for
/// an API that does not answer yet; a stopped daemon's is not, and no row changes.
#[test]
fn restore_reinstates_the_missing_instances_of_running_daemons_once_the_api_answers() {
    let instances = Arc::new(FakeInstances::new());
    let rig = rig_with(Arc::new(CrdProvisioner::new(
        instances.clone(),
        Arc::new(MemoryLease::default()),
        "default",
        CrdBounds::default(),
        Arc::new(|| 1_000),
    )));
    rig.add("r1", ProvisionState::Running, 1);
    rig.add("r2", ProvisionState::Running, 1);
    rig.add("s1", ProvisionState::Stopped, 1);
    instances.set_down(true);
    rig.block(rig.supervisor.restore()).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(instances.creates(), 0);
    // Not looked at yet, so not gone; a link outcome that comes meanwhile is not dropped.
    assert_eq!(rig.block(rig.supervisor.target("r1")), TargetState::Unknown);
    rig.block(rig.supervisor.version_mismatch("r2", "7", &["8".into()]));
    assert_eq!(rig.state("r2").kind(), StateKind::VersionMismatch);
    rig.block(rig.supervisor.linked("r2"));
    instances.set_down(false);
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while instances.creates() < 2 {
        assert!(std::time::Instant::now() < deadline, "not reinstated");
        std::thread::sleep(Duration::from_millis(50));
    }
    for id in ["r1", "r2"] {
        let made = instances.instance(&instance_name(id)).unwrap();
        assert_eq!(made.spec.daemon_id, id);
        assert_eq!(rig.state(id), ProvisionState::Running);
        assert_eq!(rig.store.get(id).unwrap().unwrap().attempt, 1);
    }
    assert!(instances.instance(&instance_name("s1")).is_none());
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while rig.block(rig.supervisor.target("r1")) != TargetState::Present {
        assert!(std::time::Instant::now() < deadline, "still pending");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// BUG-2829: a try to make an instance again holds the daemon's slot while the API is slow; the
/// link outcomes and the owner's stop that come then wait for it instead of being dropped.
#[test]
fn a_slow_reinstatement_turns_no_link_outcome_or_stop_away() {
    let rig = rig();
    let gate = Arc::new(Semaphore::new(0));
    rig.fake.gate_reinstate(gate.clone());
    rig.add("r1", ProvisionState::Running, 1);
    rig.block(rig.supervisor.restore()).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !rig.supervisor.is_busy("r1") {
        assert!(std::time::Instant::now() < deadline, "no try");
        std::thread::sleep(Duration::from_millis(5));
    }
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        gate.add_permits(1);
    });
    rig.block(rig.supervisor.version_mismatch("r1", "7", &["8".into()]));
    assert_eq!(rig.state("r1").kind(), StateKind::VersionMismatch);
    release.join().unwrap();

    let gate = Arc::new(Semaphore::new(0));
    rig.fake.gate_reinstate(gate.clone());
    rig.add("r2", ProvisionState::Running, 1);
    rig.block(rig.supervisor.restore()).unwrap();
    while !rig.supervisor.is_busy("r2") {
        std::thread::sleep(Duration::from_millis(5));
    }
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        gate.add_permits(2);
    });
    rig.block(rig.supervisor.stop("r2")).unwrap();
    rig.idle("r2");
    assert_eq!(rig.state("r2"), ProvisionState::Stopped);
    release.join().unwrap();
}

/// BUG-2829: only a try that holds the slot is waited for. While a daemon waits for its next try
/// and another operation holds its slot, a link outcome is turned away at once, as before; it does
/// not wait for that operation to end and then run on a stale row.
#[test]
fn nothing_waits_for_an_operation_while_a_daemon_waits_for_its_next_try() {
    let rig = rig();
    // Every try fails at once, so the daemon stays under reinstatement, between tries.
    let reinstate_gate = Arc::new(Semaphore::new(0));
    reinstate_gate.close();
    rig.fake.gate_reinstate(reinstate_gate);
    let stop_gate = Arc::new(Semaphore::new(0));
    rig.fake.gate_stop(stop_gate.clone());
    rig.add("r1", ProvisionState::Running, 1);
    rig.block(rig.supervisor.restore()).unwrap();
    rig.block(rig.supervisor.stop("r1")).unwrap();
    assert!(rig.supervisor.is_busy("r1"));
    let answered = rig.block(async {
        tokio::time::timeout(
            Duration::from_secs(2),
            rig.supervisor.version_mismatch("r1", "7", &["8".into()]),
        )
        .await
    });
    // #3398: nor does a start wait for it.
    let started = rig.block(async {
        tokio::time::timeout(Duration::from_secs(2), rig.supervisor.start("r1")).await
    });
    stop_gate.add_permits(1);
    assert!(answered.is_ok(), "the link outcome waited for the stop");
    assert!(matches!(started, Ok(Err(Refusal::Busy))), "{started:?}");
    rig.idle("r1");
    assert_eq!(rig.state("r1"), ProvisionState::Stopped);
}

/// #3398: a daemon stopped since the orchestrator restarted may be held by the next check of its
/// instance; a start that comes then waits for the check instead of being answered busy.
#[test]
fn a_start_during_a_check_of_the_instance_is_not_answered_busy() {
    let rig = rig();
    let gate = Arc::new(Semaphore::new(0));
    rig.fake.gate_reinstate(gate.clone());
    rig.add("r1", ProvisionState::Running, 1);
    rig.block(rig.supervisor.restore()).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !rig.supervisor.is_busy("r1") {
        assert!(std::time::Instant::now() < deadline, "no try");
        std::thread::sleep(Duration::from_millis(5));
    }
    rig.store
        .set_state("r1", &ProvisionState::Stopped, None, 2)
        .unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        gate.add_permits(1);
    });
    rig.block(rig.supervisor.start("r1")).unwrap();
    release.join().unwrap();
    rig.idle("r1");
}

#[test]
fn restore_resumes_a_stop_and_a_remove() {
    let rig = rig();
    rig.add("s1", ProvisionState::Stopping, 1);
    rig.add("g1", ProvisionState::Removing, 1);
    rig.block(rig.supervisor.restore()).unwrap();
    rig.idle("s1");
    rig.idle("g1");
    assert_eq!(rig.state("s1"), ProvisionState::Stopped);
    assert!(rig.store.get("g1").unwrap().is_none());
    let mut calls = rig.fake.calls();
    calls.sort();
    assert_eq!(calls, ["remove g1", "stop s1"]);
}

#[test]
fn stop_and_remove_follow_the_state_table() {
    let rig = rig();
    rig.add("r1", ProvisionState::Running, 1);
    rig.block(rig.supervisor.stop("r1")).unwrap();
    rig.idle("r1");
    assert_eq!(rig.state("r1"), ProvisionState::Stopped);
    rig.block(rig.supervisor.remove("r1")).unwrap();
    rig.idle("r1");
    assert!(rig.store.get("r1").unwrap().is_none());
    rig.add("x", ProvisionState::Stopped, 0);
    assert!(matches!(
        rig.block(rig.supervisor.stop("x")),
        Err(Refusal::NotAllowed(_))
    ));
}
