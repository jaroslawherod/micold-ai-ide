//! The `crd` backend against `FakeInstances` on a paused clock (#2689, T016, T022; FR-004, FR-009,
//! FR-014, FR-019, US4.2): create and start, online only after the link, listener not running,
//! the 120 s enrol clock from the first status, listener failure causes, suspend and resume,
//! remove, an orchestrator restart takes over the instance without a duplicate.

use std::sync::Arc;
use std::time::Duration;

use micold_core::fleet::daemon_instance::names::instance_name;
use micold_core::fleet::daemon_instance::{DaemonInstanceStatus, Phase, Reason, Role};
use micold_core::fleet::provisioning::{
    FailureCause, KindSettings, KubernetesSettings, ProvisionFailure, ProvisionKind, ProvisionState,
};
use micold_core::platform::cancel::CancelToken;
use micold_orchestrator::fleet::listener::lease::{LeaseApi, LeaseRecord, MemoryLease};
use micold_orchestrator::fleet::provisioned_store::{Desired, ProvisionedRow};
use micold_orchestrator::fleet::provisioning::crd::{CrdBounds, CrdProvisioner};
use micold_orchestrator::fleet::provisioning::fake_instances::FakeInstances;
use micold_orchestrator::fleet::provisioning::{
    FakeMinter, Ledger, LinkOutcome, LinkOutcomeSink, Provisioner, StartRun, Started, TargetState,
};

const ID: &str = "d1";

fn name() -> String {
    instance_name(ID)
}

fn row() -> ProvisionedRow {
    ProvisionedRow {
        id: ID.to_owned(),
        name: "my daemon".to_owned(),
        kind: ProvisionKind::Kubernetes,
        settings: KindSettings::Kubernetes(KubernetesSettings {
            image: "registry.example/daemon:1".to_owned(),
            storage_size: "1Gi".to_owned(),
            storage_class: None,
            cpu_milli: 250,
            memory_bytes: 1 << 28,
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
    provisioner: Arc<CrdProvisioner>,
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
        provisioner,
    }
}

impl Rig {
    fn start(&self) -> tokio::task::JoinHandle<Result<Started, ProvisionFailure>> {
        let run = StartRun {
            daemon: row(),
            cancel: CancelToken::new(),
            events: Arc::new(|_| {}),
            minter: FakeMinter::new(),
            links: self.links.clone(),
            ledger: Ledger::detached(),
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
        instances: rig.instances.clone(),
        lease: rig.lease.clone(),
        links: Arc::new(LinkOutcomeSink::new()),
        provisioner: rig.provisioner.clone(),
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
        instances: rig.instances.clone(),
        lease: rig.lease.clone(),
        links: links.clone(),
        provisioner: rig.provisioner.clone(),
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

/// The coordinator template as the chart installs it, with storage `retention`.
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
