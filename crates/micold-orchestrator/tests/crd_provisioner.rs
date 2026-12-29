//! The `crd` backend against `FakeInstances` on a paused clock (#2689, T016, T022; FR-004, FR-009,
//! FR-014, FR-019, US4.2): create and start, online only after the link, listener not running,
//! the 120 s enrol clock from the first status, listener failure causes, suspend and resume,
//! remove, an orchestrator restart takes over the instance without a duplicate.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::fleet::daemon_instance::{DaemonInstanceStatus, Phase, Reason, Role};
use micold_core::fleet::provisioning::{
    FailureCause, KindSettings, KubernetesSettings, ProvisionEvent, ProvisionFailure,
    ProvisionKind, ProvisionState, Room, RoomWait,
};
use micold_core::fleet::store::StoreError;
use micold_core::platform::cancel::CancelToken;
use micold_orchestrator::fleet::listener::lease::{LeaseApi, LeaseRecord, MemoryLease};
use micold_orchestrator::fleet::provisioned_store::{Desired, MadeFor, ProvisionedRow};
use micold_orchestrator::fleet::provisioning::crd::{CrdBounds, CrdProvisioner, InstanceApi as _};
use micold_orchestrator::fleet::provisioning::fake_instances::FakeInstances;
use micold_orchestrator::fleet::provisioning::worker_settings::{
    refer_to_settings, SettingsOfWorker,
};
use micold_orchestrator::fleet::provisioning::{
    FakeMinter, Ledger, LinkOutcome, LinkOutcomeSink, Provisioner, RoomPolicy, StartRun, Started,
    TargetState,
};

const ID: &str = "d1";

fn name() -> String {
    instance_name(ID)
}

fn row() -> ProvisionedRow {
    ProvisionedRow {
        made_for: MadeFor::Owner,
        id: ID.to_owned(),
        name: "my daemon".to_owned(),
        kind: ProvisionKind::Kubernetes,
        settings: KindSettings::Kubernetes(KubernetesSettings {
            image: "registry.example/daemon:1".to_owned(),
            storage_size: "1Gi".to_owned(),
            storage_class: None,
            cpu_milli: 250,
            cpu_limit_milli: None,
            memory_bytes: 1 << 28,
            memory_limit_bytes: None,
            allowed_secrets: Vec::new(),
            project_repo: None,
        }),
        desired: Desired::Running,
        state: ProvisionState::Stopped,
        attempt: 0,
        failure: None,
        target_ref: None,
        created_by: "owner".to_owned(),
        created_at: 100,
        updated_at: 100,
    }
}

struct Rig {
    instances: Arc<FakeInstances>,
    lease: Arc<MemoryLease>,
    links: Arc<LinkOutcomeSink>,
    minter: Arc<FakeMinter>,
    provisioner: Arc<CrdProvisioner>,
    waits: Arc<Mutex<Vec<RoomWait>>>,
    cancel: CancelToken,
    by_itself: bool,
}

/// A rig whose listener lease is fresh (`renewed` far in the future) or stale (`0`).
async fn rig(lease_fresh: bool) -> Rig {
    let instances = Arc::new(FakeInstances::new());
    let lease = Arc::new(MemoryLease::default());
    let renewed_secs = if lease_fresh { u64::MAX } else { 0 };
    lease
        .put(&LeaseRecord {
            holder: "listener-0".into(),
            renewed_secs,
            version: None,
        })
        .await
        .unwrap();
    let provisioner = Arc::new(CrdProvisioner::new(
        instances.clone(),
        lease.clone(),
        "default",
        CrdBounds::default(),
        Arc::new(|| 1_000_000),
    ));
    Rig {
        instances,
        lease,
        links: Arc::new(LinkOutcomeSink::new()),
        minter: FakeMinter::new(),
        provisioner,
        waits: Arc::default(),
        cancel: CancelToken::new(),
        by_itself: false,
    }
}

impl Rig {
    fn start(&self) -> tokio::task::JoinHandle<Result<Started, ProvisionFailure>> {
        self.start_for(MadeFor::Owner)
    }

    /// A start of the row made for `made_for`; what it waits for is kept in `waits`.
    fn start_for(
        &self,
        made_for: MadeFor,
    ) -> tokio::task::JoinHandle<Result<Started, ProvisionFailure>> {
        let waits = Arc::clone(&self.waits);
        let run = StartRun {
            room: RoomPolicy::of(&made_for),
            daemon: ProvisionedRow { made_for, ..row() },
            cancel: self.cancel.clone(),
            events: Arc::new(move |event| {
                if let ProvisionEvent::Waiting(wait) = event {
                    waits.lock().unwrap().push(wait);
                }
            }),
            minter: self.minter.clone(),
            links: self.links.clone(),
            ledger: Ledger::detached(),
            by_itself: self.by_itself,
        };
        let provisioner = self.provisioner.clone();
        tokio::spawn(async move { provisioner.start(run).await })
    }

    fn status(&self, phase: Phase, reason: Option<Reason>) {
        let status = DaemonInstanceStatus::new(phase);
        let status = match reason {
            Some(reason) => status.with_reason(reason),
            None => status,
        };
        self.instances.set_status(&name(), status);
    }
}

async fn advance(secs: u64) {
    tokio::time::sleep(Duration::from_secs(secs)).await;
}

fn cause(result: Result<Started, ProvisionFailure>) -> FailureCause {
    result.expect_err("the start fails").cause
}

#[tokio::test(start_paused = true)]
async fn start_creates_one_instance_and_is_online_only_after_the_link() {
    let rig = rig(true).await;
    let start = rig.start();
    advance(3).await;
    let made = rig
        .instances
        .instance(&name())
        .expect("the instance exists");
    assert_eq!(made.spec.daemon_id, ID);
    assert_eq!(made.spec.role, Role::Coordinator);
    assert_eq!(made.spec.template_ref.name, "default");
    rig.status(Phase::Ready, None);
    advance(10).await;
    assert!(!start.is_finished(), "a Ready status alone is not online");
    assert!(rig.links.report(ID, LinkOutcome::Accepted));
    let started = start.await.unwrap().unwrap();
    assert_eq!(started.target_ref, Some(name()));
    assert_eq!(rig.instances.creates(), 1);
}

#[tokio::test(start_paused = true)]
async fn no_status_within_30_s_is_listener_not_running_and_the_instance_stays() {
    let rig = rig(true).await;
    let start = rig.start();
    advance(25).await;
    assert!(!start.is_finished());
    assert_eq!(
        cause(start.await.unwrap()),
        FailureCause::ListenerNotRunning
    );
    assert!(rig.instances.instance(&name()).is_some());
}

#[tokio::test(start_paused = true)]
async fn a_stale_lease_is_listener_not_running() {
    let rig = rig(false).await;
    let start = rig.start();
    advance(3).await;
    rig.status(Phase::Starting, None);
    assert_eq!(
        cause(start.await.unwrap()),
        FailureCause::ListenerNotRunning
    );
    assert!(rig.instances.instance(&name()).is_some());
    drop(rig.lease);
}

#[tokio::test(start_paused = true)]
async fn the_enrol_clock_starts_at_the_first_status_and_deletes_the_instance() {
    let rig = rig(true).await;
    let start = rig.start();
    advance(20).await;
    rig.status(Phase::Starting, None);
    let at_status = tokio::time::Instant::now();
    let result = start.await.unwrap();
    assert!(at_status.elapsed() >= Duration::from_secs(118));
    assert_eq!(cause(result), FailureCause::LinkTimeout);
    assert!(rig.instances.instance(&name()).is_none());
}

#[tokio::test(start_paused = true)]
async fn a_listener_failure_reason_is_the_owner_cause() {
    let rig = rig(true).await;
    let start = rig.start();
    advance(3).await;
    rig.status(Phase::Failed, Some(Reason::Unschedulable));
    assert_eq!(cause(start.await.unwrap()), FailureCause::PodUnschedulable);
}

#[tokio::test(start_paused = true)]
async fn stop_suspends_and_a_restart_resumes_the_same_instance_without_a_duplicate() {
    let rig = rig(true).await;
    let start = rig.start();
    advance(3).await;
    rig.status(Phase::Ready, None);
    rig.links.report(ID, LinkOutcome::Accepted);
    start.await.unwrap().unwrap();

    rig.provisioner.stop(&row()).await.unwrap();
    assert!(rig.instances.instance(&name()).unwrap().spec.suspended);

    // A new orchestrator process over the same instances (US4.2).
    let restarted = Rig {
        minter: FakeMinter::new(),
        instances: rig.instances.clone(),
        lease: rig.lease.clone(),
        links: Arc::new(LinkOutcomeSink::new()),
        provisioner: rig.provisioner.clone(),
        waits: Arc::default(),
        cancel: CancelToken::new(),
        by_itself: false,
    };
    let again = restarted.start();
    advance(3).await;
    assert!(
        !restarted
            .instances
            .instance(&name())
            .unwrap()
            .spec
            .suspended
    );
    restarted.links.report(ID, LinkOutcome::Accepted);
    again.await.unwrap().unwrap();
    assert_eq!(rig.instances.creates(), 1);
    assert_eq!(rig.provisioner.state(&row()).await, TargetState::Present);
}

#[tokio::test(start_paused = true)]
async fn remove_deletes_the_instance_and_is_idempotent() {
    let rig = rig(true).await;
    let start = rig.start();
    advance(3).await;
    rig.status(Phase::Ready, None);
    rig.links.report(ID, LinkOutcome::Accepted);
    start.await.unwrap().unwrap();
    rig.provisioner.remove(&row()).await.unwrap();
    assert!(rig.instances.instance(&name()).is_none());
    rig.provisioner.remove(&row()).await.unwrap();
    assert_eq!(rig.provisioner.state(&row()).await, TargetState::Absent);
    assert_eq!(
        rig.provisioner.will_delete(&row()),
        vec![format!("daemon instance {}", name())]
    );
}

/// BUG-2829: an instance whose pod found no certificate on its volume can never link again.
#[tokio::test(start_paused = true)]
async fn an_instance_on_a_volume_without_its_certificate_is_emptied() {
    let rig = rig(true).await;
    assert!(rig.provisioner.reinstate(&row()).await.unwrap());
    rig.status(Phase::Starting, Some(Reason::CrashLoop));
    assert_eq!(rig.provisioner.state(&row()).await, TargetState::Present);
    rig.status(Phase::Starting, Some(Reason::IdentityMissing));
    assert_eq!(rig.provisioner.state(&row()).await, TargetState::Emptied);
}

#[tokio::test(start_paused = true)]
async fn the_api_down_is_unknown_state() {
    let rig = rig(true).await;
    rig.instances.set_down(true);
    assert_eq!(rig.provisioner.state(&row()).await, TargetState::Unknown);
}

#[tokio::test(start_paused = true)]
async fn a_failed_status_from_an_earlier_generation_is_ignored_on_takeover() {
    let rig = rig(true).await;
    let start = rig.start();
    advance(3).await;
    rig.status(Phase::Ready, None);
    rig.links.report(ID, LinkOutcome::Accepted);
    start.await.unwrap().unwrap();
    rig.provisioner.stop(&row()).await.unwrap();
    let generation = rig.instances.instance(&name()).unwrap().generation;
    let stale = DaemonInstanceStatus {
        observed_generation: Some(generation),
        ..DaemonInstanceStatus::new(Phase::Failed).with_reason(Reason::CrashLoop)
    };
    rig.instances.set_status(&name(), stale);

    let links = Arc::new(LinkOutcomeSink::new());
    let restarted = Rig {
        minter: FakeMinter::new(),
        instances: rig.instances.clone(),
        lease: rig.lease.clone(),
        links: links.clone(),
        provisioner: rig.provisioner.clone(),
        waits: Arc::default(),
        cancel: CancelToken::new(),
        by_itself: false,
    };
    let again = restarted.start();
    advance(3).await;
    assert!(rig.instances.instance(&name()).unwrap().generation > generation);
    links.report(ID, LinkOutcome::Accepted);
    again.await.unwrap().unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_api_that_stays_down_while_waiting_is_internal_not_listener_not_running() {
    let rig = rig(true).await;
    let start = rig.start();
    advance(3).await;
    rig.instances.set_down(true);
    assert_eq!(cause(start.await.unwrap()), FailureCause::Internal);
}

const ROOM: [(Reason, Room); 3] = [
    (Reason::TemplateFull, Room::Place),
    (Reason::Unschedulable, Room::Node),
    (Reason::QuotaExceeded, Room::Quota),
];

fn worker() -> MadeFor {
    MadeFor::Worker {
        coordinator: "c1".to_owned(),
    }
}

/// #2915 R3: a worker's row makes an instance of role `worker` whose parent is its coordinator's
/// stable name.
#[tokio::test(start_paused = true)]
async fn a_workers_instance_has_its_role_and_its_coordinators_stable_name() {
    let rig = rig(true).await;
    let _start = rig.start_for(worker());
    advance(3).await;
    let spec = rig.instances.instance(&name()).unwrap().spec;
    assert_eq!(spec.role, Role::Worker);
    assert_eq!(spec.parent.as_ref().unwrap().name, "coordinator-c1");
    assert_eq!(spec.refusal(), None);
}

/// #2915 R5: a worker's start waits for room as long as a daemon may take to enrol; then it ends
/// with what the cluster said, and its instance is gone.
#[tokio::test(start_paused = true)]
async fn a_worker_waits_for_room_within_the_bound_and_ends_without_a_failed_attempt() {
    for (reason, room) in ROOM {
        let rig = rig(true).await;
        let start = rig.start_for(worker());
        advance(3).await;
        rig.status(Phase::Pending, Some(reason));
        let since = tokio::time::Instant::now();
        let failure = start.await.unwrap().unwrap_err();
        assert!(since.elapsed() >= Duration::from_secs(118), "{reason:?}");
        assert_eq!(failure.cause, FailureCause::NoRoom(room));
        assert_eq!(failure.output, reason.message());
        assert!(rig.instances.instance(&name()).is_none());
        let waits = rig.waits.lock().unwrap();
        assert_eq!(waits.len(), 1, "told once: {waits:?}");
        assert_eq!(waits[0].room, room);
    }
}

/// #2968 FR-009: whatever ends a start, the volume of a worker that may have enrolled, revoked since or
/// not, is not deleted with the instance; that of one that never did, and of any other daemon, is.
#[tokio::test(start_paused = true)]
async fn a_given_up_worker_keeps_its_volume_unless_it_never_enrolled() {
    // Without room for as long as it may take; placed and never linked; and cancelled.
    let give_ups = [
        (Some(Some(Reason::Unschedulable)), "room"),
        (Some(None), "enrol"),
        (None, "cancel"),
    ];
    for (reason, by) in give_ups {
        for (enrolled, unreadable) in [(true, false), (false, true), (false, false)] {
            let rig = rig(true).await;
            if enrolled {
                rig.minter.has_enrolled(ID);
            }
            if unreadable {
                rig.minter.unreadable();
            }
            let start = rig.start_for(worker());
            advance(3).await;
            match reason {
                Some(reason) => rig.status(Phase::Starting, reason),
                None => rig.cancel.cancel(),
            }
            start.await.unwrap().expect_err("it is given up");
            let left = rig.instances.instance(&name());
            let suspended = left.map(|view| view.spec.suspended);
            let keeps = (enrolled || unreadable).then_some(true);
            assert_eq!(suspended, keeps, "{by}: {enrolled} {unreadable}");
        }
    }
    // An owner's daemon goes as before.
    let rig = rig(true).await;
    rig.minter.has_enrolled(ID);
    let start = rig.start();
    advance(3).await;
    rig.status(Phase::Starting, None);
    start.await.unwrap().expect_err("it does not link");
    assert!(rig.instances.instance(&name()).is_none());
}

/// #2915 R4: the enrol clock runs from the first status that waits for no room.
#[tokio::test(start_paused = true)]
async fn the_enrol_clock_is_held_while_a_worker_or_a_coordinator_waits_for_room() {
    for (made_for, waited) in [(worker(), 100), (MadeFor::Coordinator, 3600)] {
        let rig = rig(true).await;
        let start = rig.start_for(made_for);
        advance(3).await;
        rig.status(Phase::Starting, Some(Reason::Unschedulable));
        advance(waited).await;
        assert!(!start.is_finished());
        rig.status(Phase::Starting, None);
        let placed = tokio::time::Instant::now();
        advance(100).await;
        assert!(!start.is_finished(), "its own 120 s");
        assert_eq!(cause(start.await.unwrap()), FailureCause::LinkTimeout);
        assert!(placed.elapsed() >= Duration::from_secs(118));
    }
}

/// #2915 R5: a daemon an owner adds has one clock over all, as before.
#[tokio::test(start_paused = true)]
async fn an_owners_daemon_waits_for_room_within_the_enrol_bound() {
    let rig = rig(true).await;
    let start = rig.start();
    advance(3).await;
    rig.status(Phase::Pending, Some(Reason::TemplateFull));
    let since = tokio::time::Instant::now();
    assert_eq!(cause(start.await.unwrap()), FailureCause::LinkTimeout);
    assert!(since.elapsed() <= Duration::from_secs(125));
    assert!(rig.waits.lock().unwrap().is_empty());
}

/// #3064: the retention `delete` takes the volume with the instance, so one whose daemon did not link
/// because its certificate expired is suspended and stays.
#[tokio::test(start_paused = true)]
async fn an_expired_daemon_that_does_not_link_keeps_its_instance_and_volume() {
    let rig = rig(true).await;
    rig.minter.all_expired();
    let start = rig.start();
    advance(3).await;
    rig.status(Phase::Starting, None);
    assert_eq!(cause(start.await.unwrap()), FailureCause::LinkTimeout);
    let kept =
        micold_orchestrator::fleet::provisioning::crd::InstanceApi::list(rig.instances.as_ref())
            .await
            .unwrap();
    assert_eq!(kept.len(), 1);
    assert!(kept[0].1.spec.suspended);
}

/// #2915: an image that is not pulled and a volume that is not bound are told as such.
#[tokio::test(start_paused = true)]
async fn what_keeps_a_placed_pod_down_is_the_cause_of_the_timeout() {
    for (reason, want) in [
        (Reason::ImagePull, FailureCause::ImagePull),
        (Reason::StorageFailed, FailureCause::StorageFailed),
        (Reason::CrashLoop, FailureCause::LinkTimeout),
    ] {
        let rig = rig(true).await;
        let start = rig.start_for(worker());
        advance(3).await;
        rig.status(Phase::Starting, Some(reason));
        assert_eq!(cause(start.await.unwrap()), want);
    }
}

/// The coordinator template as the chart installs it, with storage `retention`.
/// #2820: an instance rolls while its template change is applied, not while it waits its turn.
#[tokio::test(start_paused = true)]
async fn only_an_instance_being_updated_is_rolling() {
    let rig = rig(true).await;
    let _start = rig.start();
    advance(3).await;
    for (phase, reason, rolls) in [
        (Phase::Ready, None, false),
        (Phase::Updating, None, true),
        (Phase::Updating, Some(Reason::ImagePull), true),
        (Phase::Updating, Some(Reason::RolloutPending), false),
    ] {
        rig.status(phase, reason);
        assert_eq!(
            rig.provisioner.rolling(&row()).await,
            Some(rolls),
            "{phase:?} {reason:?}"
        );
    }
}

fn coordinator_template(
    retention: &str,
) -> micold_core::fleet::daemon_instance::DaemonTemplateSpec {
    serde_json::from_value(serde_json::json!({
        "image": "micold-daemon:1",
        "roles": {
            "coordinator": {"cpu": {"requests": "500m"}, "memory": {"requests": "512Mi"}},
            "worker": {"cpu": {"requests": "100m"}, "memory": {"requests": "128Mi"}}
        },
        "storage": {"size": "1Gi", "retention": retention},
    }))
    .unwrap()
}

#[tokio::test]
async fn a_coordinator_start_reads_the_template_retention_and_refusal() {
    use micold_core::coordination::coordinator_pod::TemplateSeen;
    use micold_orchestrator::fleet::provisioning::crd::read_template;
    use micold_orchestrator::fleet::provisioning::fake_instances::FakeTemplates;

    let templates = FakeTemplates::new();
    assert_eq!(
        read_template(&templates, "default").await,
        TemplateSeen::Missing
    );
    templates.put("default", coordinator_template("delete"));
    assert_eq!(
        read_template(&templates, "default").await,
        TemplateSeen::Ready
    );
    templates.put("keep", coordinator_template("keep"));
    assert_eq!(read_template(&templates, "keep").await, TemplateSeen::Keep);
    let mut tiny = coordinator_template("delete");
    tiny.roles.coordinator.cpu =
        micold_core::fleet::daemon_instance::ResourceQuantities::both("1m");
    templates.put("tiny", tiny);
    assert_eq!(
        read_template(&templates, "tiny").await,
        TemplateSeen::Missing
    );
    templates.set_down(true);
    assert_eq!(
        read_template(&templates, "default").await,
        TemplateSeen::NotRead
    );
}

/// BUG-2829: a daemon recorded running whose instance went with its cluster gets it again under the
/// same name and id, resumed; one that is there is left as it is, status and all.
#[tokio::test(start_paused = true)]
async fn reinstate_makes_a_missing_instance_and_leaves_a_present_one() {
    let rig = rig(true).await;
    assert_eq!(rig.provisioner.reinstate(&row()).await, Ok(true));
    let made = rig.instances.instance(&name()).unwrap();
    assert_eq!(
        (made.spec.daemon_id.as_str(), made.spec.suspended),
        (ID, false)
    );
    rig.status(Phase::Ready, None);
    let before = rig.instances.instance(&name());
    assert_eq!(rig.provisioner.reinstate(&row()).await, Ok(false));
    assert_eq!(rig.instances.instance(&name()), before);
    assert_eq!(rig.instances.creates(), 1);
    rig.instances.set_down(true);
    assert!(rig.provisioner.reinstate(&row()).await.is_err());
}

/// The daemon of [`row`] works on a project whose values are `project-1`, unless the store is down.
struct OfWorker(Result<Option<&'static str>, ()>);

impl SettingsOfWorker for OfWorker {
    fn settings_of(&self, daemon: &str) -> Result<Option<String>, StoreError> {
        assert_eq!(daemon, ID);
        let down = |()| StoreError::Unavailable {
            target: "worker pods".into(),
            reason: "down".into(),
        };
        self.0.map(|name| name.map(str::to_owned)).map_err(down)
    }
}

fn provisioner_of(instances: &Arc<FakeInstances>, of_worker: OfWorker) -> CrdProvisioner {
    CrdProvisioner::new(
        instances.clone(),
        Arc::new(MemoryLease::default()),
        "default",
        CrdBounds::default(),
        Arc::new(|| 1_000_000),
    )
    .with_settings(Arc::new(of_worker))
}

fn reference(instances: &FakeInstances, name: &str) -> Option<String> {
    let view = instances.instance(name).unwrap();
    view.spec.worker_settings_ref.map(|r| r.name)
}

/// #2996 FR-037: a worker's instance names its project's values, a coordinator's names none, and a
/// worker is not made without them because the store did not answer.
#[tokio::test]
async fn a_worker_instance_refers_to_its_projects_values_and_a_coordinators_does_not() {
    let worker = ProvisionedRow {
        made_for: worker(),
        ..row()
    };
    let instances = Arc::new(FakeInstances::new());
    let made = provisioner_of(&instances, OfWorker(Ok(Some("project-1"))));
    assert_eq!(made.reinstate(&worker).await, Ok(true));
    assert_eq!(reference(&instances, &name()).as_deref(), Some("project-1"));
    let spec = instances.instance(&name()).unwrap().spec;
    assert_eq!(spec.refusal(), None);

    for made_for in [MadeFor::Owner, MadeFor::Coordinator] {
        let instances = Arc::new(FakeInstances::new());
        let made = provisioner_of(&instances, OfWorker(Ok(Some("project-1"))));
        let coordinator = ProvisionedRow { made_for, ..row() };
        assert_eq!(made.reinstate(&coordinator).await, Ok(true));
        assert_eq!(reference(&instances, &name()), None);
    }

    let instances = Arc::new(FakeInstances::new());
    let made = provisioner_of(&instances, OfWorker(Err(())));
    assert!(made.reinstate(&worker).await.is_err());
    assert_eq!(instances.instance(&name()), None);
}

/// #2996 R1: workers made before the upgrade get the reference once; what has one, what is no
/// worker and what is gone are left alone, and one that fails does not keep the others.
#[tokio::test]
async fn an_existing_worker_instance_is_given_the_reference_once() {
    let instances = Arc::new(FakeInstances::new());
    let made = provisioner_of(&instances, OfWorker(Ok(None)));
    let of = |id: &str, made_for| ProvisionedRow {
        id: id.to_owned(),
        made_for,
        ..row()
    };
    assert_eq!(made.reinstate(&of(ID, worker())).await, Ok(true));
    assert_eq!(
        made.reinstate(&of("c1", MadeFor::Coordinator)).await,
        Ok(true)
    );
    assert_eq!(reference(&instances, &name()), None);
    let workers = [
        (instance_name("gone"), "project-0".to_owned()),
        (instance_name("c1"), "project-0".to_owned()),
        (name(), "project-1".to_owned()),
    ];

    instances.set_down(true);
    assert!(refer_to_settings(&*instances, &workers).await.is_err());
    instances.set_down(false);
    for _ in 0..2 {
        assert_eq!(refer_to_settings(&*instances, &workers).await, Ok(()));
        assert_eq!(reference(&instances, &name()).as_deref(), Some("project-1"));
        assert_eq!(reference(&instances, &instance_name("c1")), None);
    }
    assert_eq!(instances.referred(), [name()], "patched once");
}

/// #2996: the reference makes a new generation of the instance, and the listener writes no other
/// status on a worker whose volume is gone. The loss is still told, whether it was found before the
/// reference was given or between the read and the write.
#[tokio::test]
async fn a_lost_volume_is_still_told_after_the_instance_got_the_reference() {
    let instances = Arc::new(FakeInstances::new());
    let made = provisioner_of(&instances, OfWorker(Ok(None)));
    let worker = ProvisionedRow {
        made_for: worker(),
        ..row()
    };
    assert_eq!(made.reinstate(&worker).await, Ok(true));
    let lost = DaemonInstanceStatus {
        observed_generation: Some(1),
        ..DaemonInstanceStatus::new(Phase::Failed).with_reason(Reason::IdentityMissing)
    };
    instances.set_status(&name(), lost);
    assert_eq!(made.state(&worker).await, TargetState::Emptied);
    let workers = [(name(), "project-1".to_owned())];
    assert_eq!(refer_to_settings(&*instances, &workers).await, Ok(()));
    assert_eq!(instances.instance(&name()).unwrap().generation, 2);
    assert_eq!(made.state(&worker).await, TargetState::Emptied);
}

/// A rig whose starts are the orchestrator's own (#3074).
async fn own_rig() -> Rig {
    Rig {
        by_itself: true,
        ..rig(true).await
    }
}

/// #3074 T008 (research R8): nobody waits for this start, and the first pull of the image can take
/// longer than the bound of a person's start.
#[tokio::test(start_paused = true)]
async fn a_start_by_itself_waits_a_quarter_of_an_hour_while_no_reason_is_named() {
    let rig = own_rig().await;
    let start = rig.start();
    advance(3).await;
    rig.status(Phase::Starting, None);
    advance(14 * 60).await;
    assert!(!start.is_finished(), "slow is not failed");
    assert_eq!(cause(start.await.unwrap()), FailureCause::LinkTimeout);
    let kept = rig.instances.instance(&name()).expect("it is not deleted");
    assert!(!kept.spec.suspended, "nor suspended");
}

/// #3074 T008: what the listener names ends the start at the bound a person's has, and is its cause.
#[tokio::test(start_paused = true)]
async fn a_start_by_itself_ends_at_the_usual_bound_for_a_named_reason() {
    for (reason, want) in [
        (Reason::ImagePull, FailureCause::ImagePull),
        (Reason::TemplateFull, FailureCause::Internal),
        (Reason::CrashLoop, FailureCause::Internal),
    ] {
        let rig = own_rig().await;
        let start = rig.start();
        let began = tokio::time::Instant::now();
        advance(3).await;
        let mut status = DaemonInstanceStatus::new(Phase::Starting).with_reason(reason);
        status.message = Some("in the listener's words".to_owned());
        rig.instances.set_status(&name(), status);
        let failure = start.await.unwrap().expect_err("it fails");
        assert_eq!(failure.cause, want, "{reason:?}");
        assert_eq!(failure.output, "in the listener's words");
        assert!(began.elapsed() < Duration::from_secs(150));
        assert!(rig.instances.instance(&name()).is_some());
    }
}

/// #3074 T006 (FR-027): the supervisor decides what becomes of the instance, once the row says how
/// the start ended.
#[tokio::test(start_paused = true)]
async fn a_start_by_itself_that_is_cancelled_leaves_its_instance() {
    let rig = own_rig().await;
    let start = rig.start();
    advance(3).await;
    rig.cancel.cancel();
    assert_eq!(cause(start.await.unwrap()), FailureCause::Cancelled);
    assert!(rig.instances.instance(&name()).is_some());
}

/// #3074 (FR-013): the daemon of an instance that goes down may dial once more, and does not run.
#[tokio::test(start_paused = true)]
async fn an_instance_that_goes_down_may_not_run() {
    let rig = own_rig().await;
    let may_run = || async { rig.provisioner.may_run(&row()).await };
    assert!(!may_run().await, "none is there");
    let _start = rig.start();
    advance(1).await;
    assert!(may_run().await);
    rig.instances.set_down(true);
    assert!(may_run().await, "the API does not say");
    rig.instances.set_down(false);
    rig.provisioner.stop(&row()).await.unwrap();
    assert!(!may_run().await, "suspended");
    rig.instances.set_suspended(&name(), false).await.unwrap();
    rig.instances.set_deleting(&name());
    assert!(!may_run().await, "its finalizer still holds it");
    assert_eq!(rig.provisioner.state(&row()).await, TargetState::Present);
}
