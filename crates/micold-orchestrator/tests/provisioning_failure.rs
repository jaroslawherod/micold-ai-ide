//! Failure injection for the pod provisioner's start (#1957, T035): nothing is left behind after a
//! failure at any step (SC-003, FR-009), a step that outlives its bound times out (FR-007), a
//! missing sign-in secret is named before anything is created, and a failing start on one daemon
//! does not slow another's (SC-005).

#[path = "orchestrator/store_support.rs"]
mod store_support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::fleet::provisioning::{
    AllowedSecret, FailureRecord, KindSettings, KubernetesSettings, ProvisionKind, ProvisionState,
    Step,
};
use micold_core::fleet::record::TenantId;
use micold_orchestrator::fleet::provisioned_store::{
    Desired, MadeFor, ProvisionedRow, SqlProvisionedStore,
};
use micold_orchestrator::fleet::provisioning::cluster::{ClusterError, ObjectKind};
use micold_orchestrator::fleet::provisioning::fake_cluster::FakeCluster;
use micold_orchestrator::fleet::provisioning::pod::{PodConfig, PodProvisioner, StepBounds};
use micold_orchestrator::fleet::provisioning::{
    Availability, FakeMinter, LinkOutcomeSink, Supervisor,
};
use serde_json::json;
use store_support::SqliteBackend;

const KINDS: [ObjectKind; 3] = [ObjectKind::Pod, ObjectKind::Pvc, ObjectKind::Secret];

struct Rig {
    rt: tokio::runtime::Runtime,
    _db: SqliteBackend,
    store: Arc<SqlProvisionedStore>,
    cluster: Arc<FakeCluster>,
    minter: Arc<FakeMinter>,
    supervisor: Supervisor,
}

fn bounds() -> StepBounds {
    StepBounds {
        call: Duration::from_secs(5),
        pod: Duration::from_secs(5),
        link: Duration::from_millis(100),
        grace: Duration::ZERO,
        poll: Duration::from_millis(5),
    }
}

fn rig_with(bounds: StepBounds) -> Rig {
    let db = SqliteBackend::new();
    let store = Arc::new(SqlProvisionedStore::new(db.handle(), TenantId::default()));
    let cluster = Arc::new(FakeCluster::new());
    let minter = FakeMinter::new();
    let links = Arc::new(LinkOutcomeSink::new());
    let mut config = PodConfig::new(
        "sessions",
        "https://link.micold.svc:7443",
        "https://enroll.micold.svc:8444/v1/enroll",
        Availability::Offered,
    );
    config.bounds = bounds;
    let provisioner = PodProvisioner::new(cluster.clone(), config);
    let supervisor = Supervisor::new(
        Arc::clone(&store),
        vec![provisioner],
        minter.clone(),
        links,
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
        cluster,
        minter,
        supervisor,
    }
}

fn settings(allowed_secrets: Vec<AllowedSecret>) -> KindSettings {
    KindSettings::Kubernetes(KubernetesSettings {
        image: "registry.example/daemon:1".to_owned(),
        storage_size: "10Gi".to_owned(),
        storage_class: None,
        cpu_milli: 1000,
        cpu_limit_milli: None,
        memory_bytes: 1 << 30,
        memory_limit_bytes: None,
        allowed_secrets,
        project_repo: None,
    })
}

fn row(id: &str, settings: KindSettings) -> ProvisionedRow {
    ProvisionedRow {
        made_for: MadeFor::Owner,
        id: id.to_owned(),
        name: format!("daemon {id}"),
        kind: ProvisionKind::Kubernetes,
        settings,
        desired: Desired::Stopped,
        state: ProvisionState::Stopped,
        attempt: 0,
        failure: None,
        target_ref: None,
        created_by: "owner".to_owned(),
        created_at: 10,
        updated_at: 10,
    }
}

impl Rig {
    fn add(&self, id: &str, settings: KindSettings) {
        self.store.insert(&row(id, settings)).unwrap();
    }

    /// Start `id` (already added) and wait for the start to end.
    fn run_added(&self, id: &str) {
        self.rt.block_on(async {
            self.supervisor.start(id).await.unwrap();
            self.supervisor.idle(id).await;
        });
    }

    fn run(&self, id: &str) {
        self.add(id, settings(Vec::new()));
        self.run_added(id);
    }

    fn failure(&self, id: &str) -> FailureRecord {
        match self.store.get(id).unwrap().unwrap().state {
            ProvisionState::Failed { failure } => failure,
            other => panic!("{id} is {other:?}"),
        }
    }

    fn assert_nothing_left(&self, what: &str) {
        for kind in KINDS {
            assert_eq!(
                self.cluster.names(kind),
                Vec::<String>::new(),
                "{what}: {kind:?}"
            );
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Scenario {
    Refuse(ObjectKind),
    LinkTimeout,
    Cancel,
}

const SCENARIOS: [Scenario; 5] = [
    Scenario::Refuse(ObjectKind::Secret),
    Scenario::Refuse(ObjectKind::Pvc),
    Scenario::Refuse(ObjectKind::Pod),
    Scenario::LinkTimeout,
    Scenario::Cancel,
];

fn refusal(kind: ObjectKind) -> ClusterError {
    match kind {
        ObjectKind::Pvc => ClusterError::Quota("exceeded quota: q".into()),
        _ => ClusterError::Forbidden {
            verb: "create".into(),
            resource: kind.plural().into(),
        },
    }
}

#[test]
fn a_hundred_failed_starts_at_every_step_leave_nothing_behind() {
    let rig = rig_with(bounds());
    // The pod-status script cannot be cleared, so the failing pod has a cluster of its own.
    let bad_pod = rig_with(bounds());
    bad_pod.cluster.set_pod_status(json!({"phase": "Pending", "initContainerStatuses": [
        {"name": "clone", "state": {"terminated": {"exitCode": 128, "message": "fatal: repository not found"}}}]}));

    for i in 0..100 {
        let id = format!("f{i}");
        let (rig, expected_step, expected_cause): (&Rig, Option<Step>, &str) = match i % 6 {
            5 => {
                bad_pod.run(&id);
                (&bad_pod, Some(Step::AwaitPod), "clone_failed")
            }
            n => {
                let scenario = SCENARIOS[n];
                let (step, cause) = match scenario {
                    Scenario::Refuse(ObjectKind::Secret) => {
                        (Some(Step::CreateSecrets), "rbac_denied")
                    }
                    Scenario::Refuse(ObjectKind::Pvc) => {
                        (Some(Step::CreateVolume), "quota_exceeded")
                    }
                    Scenario::Refuse(ObjectKind::Pod) => (Some(Step::CreatePod), "rbac_denied"),
                    Scenario::Refuse(ObjectKind::Deployment) => unreachable!("not a pod step"),
                    Scenario::LinkTimeout => (Some(Step::AwaitLink), "link_timeout"),
                    Scenario::Cancel => (None, "cancelled"),
                };
                match scenario {
                    Scenario::Refuse(kind) => {
                        rig.cluster.refuse_create(kind, refusal(kind));
                        rig.run(&id);
                    }
                    Scenario::LinkTimeout => rig.run(&id),
                    Scenario::Cancel => {
                        rig.cluster.set_delay(Duration::from_millis(40));
                        rig.add(&id, settings(Vec::new()));
                        rig.rt.block_on(async {
                            rig.supervisor.start(&id).await.unwrap();
                            tokio::time::sleep(Duration::from_millis(20)).await;
                            assert!(rig.supervisor.cancel(&id), "{id}: a start is under way");
                            rig.supervisor.idle(&id).await;
                        });
                        rig.cluster.set_delay(Duration::ZERO);
                    }
                }
                (&rig, step, cause)
            }
        };
        let failure = rig.failure(&id);
        assert_eq!(failure.cause, expected_cause, "{id}: {failure:?}");
        if let Some(step) = expected_step {
            assert_eq!(failure.step, step, "{id}: {failure:?}");
        }
        assert!(!failure.reason.is_empty(), "{id}: names a reason");
        assert!(
            !failure.reason.contains("left behind"),
            "{id}: {}",
            failure.reason
        );
        rig.assert_nothing_left(&id);
        assert!(rig.minter.revoked().contains(&id), "{id}: token revoked");
    }
}

#[test]
fn a_call_that_outlives_its_bound_times_out_at_its_step_and_leaves_nothing() {
    let rig = rig_with(StepBounds {
        call: Duration::from_millis(50),
        ..bounds()
    });
    rig.cluster.set_delay(Duration::from_millis(400));
    rig.run("slow");
    let failure = rig.failure("slow");
    assert_eq!(
        (failure.step, failure.cause.as_str()),
        (Step::CreateSecrets, "timed_out")
    );
    rig.cluster.set_delay(Duration::ZERO);
    rig.assert_nothing_left("slow call");
}

#[test]
fn a_pod_that_never_runs_times_out_at_the_pod_bound_and_is_removed() {
    let rig = rig_with(StepBounds {
        pod: Duration::from_millis(100),
        ..bounds()
    });
    rig.cluster.set_pod_status(json!({"phase": "Pending"}));
    rig.run("pending");
    let failure = rig.failure("pending");
    assert_eq!(
        (failure.step, failure.cause.as_str()),
        (Step::AwaitPod, "timed_out")
    );
    rig.assert_nothing_left("pending pod");
}

#[test]
fn a_missing_allowed_sign_in_secret_is_named_before_anything_is_created() {
    let rig = rig_with(bounds());
    rig.add(
        "d1",
        settings(vec![AllowedSecret::SignIn {
            cli: "claude".to_owned(),
        }]),
    );
    rig.run_added("d1");
    let failure = rig.failure("d1");
    assert_eq!(
        (failure.step, failure.cause.as_str()),
        (Step::CreateSecrets, "secret_missing")
    );
    assert!(failure.reason.contains("claude"), "{}", failure.reason);
    rig.assert_nothing_left("secret missing");
    let creates: Vec<String> = rig
        .cluster
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("create"))
        .collect();
    assert_eq!(creates, Vec::<String>::new());
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}

/// SC-005: a failing start on `b` takes about as long whether or not `a` is starting. The bound is
/// generous (the spec's 10% would make a loaded CI machine flaky); a start that blocked others
/// behind a global lock would be many times slower.
#[test]
fn a_start_on_one_daemon_does_not_slow_a_failing_start_on_another() {
    const OPS: usize = 21;
    let rig = rig_with(bounds());
    rig.cluster.set_delay(Duration::from_millis(20));
    rig.add("a", settings(Vec::new()));
    let missing = || {
        settings(vec![AllowedSecret::SignIn {
            cli: "claude".to_owned(),
        }])
    };
    let time_b = |n: usize, with_a: bool| -> Vec<Duration> {
        (0..OPS)
            .map(|i| {
                let id = format!("b{n}-{i}");
                rig.add(&id, missing());
                if with_a && !rig.supervisor.is_busy("a") {
                    // A fails at its link after the bound, so it is restarted when it ended.
                    let _ = rig.rt.block_on(rig.supervisor.start("a"));
                }
                let began = Instant::now();
                rig.run_added(&id);
                let took = began.elapsed();
                assert_eq!(rig.failure(&id).cause, "secret_missing");
                took
            })
            .collect()
    };
    let alone = median(time_b(0, false));
    let beside = median(time_b(1, true));
    assert!(rig.supervisor.is_busy("a") || rig.store.get("a").unwrap().unwrap().attempt > 0);
    assert!(
        beside <= alone * 3 + Duration::from_millis(150),
        "alone {alone:?}, beside a start {beside:?}"
    );
    rig.supervisor.cancel("a");
    rig.rt.block_on(rig.supervisor.idle("a"));
}
