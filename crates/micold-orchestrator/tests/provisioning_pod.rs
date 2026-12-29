//! The pod provisioner's start against a `FakeCluster` (#1957, T030): the steps in order, what a
//! failed start leaves behind, name clashes and when the kind is not offered.

#[path = "orchestrator/store_support.rs"]
mod store_support;

use std::sync::Arc;
use std::time::Duration;

use micold_core::fleet::provisioning::pod::{labels, names, DAEMON_LABEL, MANAGED_BY_LABEL};
use micold_core::fleet::provisioning::{
    FailureRecord, KindSettings, KubernetesSettings, ProvisionKind, ProvisionState, Step,
};
use micold_core::fleet::record::TenantId;
use micold_orchestrator::fleet::provisioned_store::{
    Desired, MadeFor, ProvisionedRow, SqlProvisionedStore,
};
use micold_orchestrator::fleet::provisioning::cluster::{ClusterError, ObjectKind};
use micold_orchestrator::fleet::provisioning::fake_cluster::FakeCluster;
use micold_orchestrator::fleet::provisioning::pod::{
    availability, PodConfig, PodProvisioner, StepBounds,
};
use micold_orchestrator::fleet::provisioning::{
    Availability, FakeMinter, LinkOutcome, LinkOutcomeSink, Provisioner as _, Refusal, Supervisor,
};
use serde_json::json;
use store_support::SqliteBackend;

struct Rig {
    rt: tokio::runtime::Runtime,
    _db: SqliteBackend,
    store: Arc<SqlProvisionedStore>,
    cluster: Arc<FakeCluster>,
    minter: Arc<FakeMinter>,
    links: Arc<LinkOutcomeSink>,
    target: Arc<PodProvisioner>,
    supervisor: Supervisor,
}

fn bounds() -> StepBounds {
    StepBounds {
        call: Duration::from_secs(5),
        pod: Duration::from_secs(5),
        link: Duration::from_millis(300),
        grace: Duration::ZERO,
        poll: Duration::from_millis(5),
    }
}

fn rig_with(availability: Availability) -> Rig {
    let db = SqliteBackend::new();
    let store = Arc::new(SqlProvisionedStore::new(db.handle(), TenantId::default()));
    let cluster = Arc::new(FakeCluster::new());
    let minter = FakeMinter::new();
    let links = Arc::new(LinkOutcomeSink::new());
    let mut config = PodConfig::new(
        "sessions",
        "https://link.micold.svc:7443",
        "https://enroll.micold.svc:8444/v1/enroll",
        availability,
    );
    config.bounds = bounds();
    let provisioner = PodProvisioner::new(cluster.clone(), config);
    let target = provisioner.clone();
    let supervisor = Supervisor::new(
        Arc::clone(&store),
        vec![provisioner.clone()],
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
        cluster,
        minter,
        links,
        target,
        supervisor,
    }
}

fn rig() -> Rig {
    rig_with(Availability::Offered)
}

fn row(id: &str) -> ProvisionedRow {
    ProvisionedRow {
        made_for: MadeFor::Owner,
        id: id.to_owned(),
        name: format!("daemon {id}"),
        kind: ProvisionKind::Kubernetes,
        settings: KindSettings::Kubernetes(KubernetesSettings {
            image: "registry.example/daemon:1".to_owned(),
            storage_size: "10Gi".to_owned(),
            storage_class: None,
            cpu_milli: 1000,
            cpu_limit_milli: None,
            memory_bytes: 1 << 30,
            memory_limit_bytes: None,
            allowed_secrets: Vec::new(),
            project_repo: None,
        }),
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
    fn run(&self, id: &str) -> ProvisionState {
        self.store.insert(&row(id)).unwrap();
        self.rt.block_on(async {
            self.supervisor.start(id).await.unwrap();
            self.supervisor.idle(id).await;
        });
        self.store.get(id).unwrap().unwrap().state
    }

    /// The next start of the daemon `id`, which has a row, by the orchestrator itself (#3074).
    fn again_by_itself(&self, id: &str) -> ProvisionState {
        self.rt.block_on(async {
            self.supervisor.start_by_itself(id).await.unwrap();
            self.supervisor.idle(id).await;
        });
        self.store.get(id).unwrap().unwrap().state
    }

    /// The daemon links as soon as its pod exists.
    fn link_when_the_pod_exists(&self, id: &str, outcome: LinkOutcome) {
        let (cluster, links, id) = (
            Arc::clone(&self.cluster),
            Arc::clone(&self.links),
            id.to_owned(),
        );
        self.rt.spawn(async move {
            let pod = names(&id).pod;
            loop {
                if cluster.names(ObjectKind::Pod).contains(&pod)
                    && links.report(&id, outcome.clone())
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        });
    }

    /// The claim of an earlier start of `id`.
    fn has_a_volume(&self, id: &str) {
        let ours = labels(id);
        let ours: Vec<(&str, &str)> = ours.iter().map(|(k, v)| (k.as_ref(), v.as_ref())).collect();
        self.cluster.seed(ObjectKind::Pvc, &names(id).pvc, &ours);
    }

    fn failure(&self, id: &str) -> FailureRecord {
        match self.store.get(id).unwrap().unwrap().state {
            ProvisionState::Failed { failure } => failure,
            other => panic!("{id} is {other:?}"),
        }
    }

    fn nothing_left(&self) {
        for kind in [ObjectKind::Pod, ObjectKind::Pvc, ObjectKind::Secret] {
            assert_eq!(self.cluster.names(kind), Vec::<String>::new(), "{kind:?}");
        }
    }
}

#[test]
fn a_start_creates_secrets_volume_and_pod_in_order_and_ends_running() {
    let rig = rig();
    rig.link_when_the_pod_exists("d1", LinkOutcome::Accepted);
    assert_eq!(rig.run("d1"), ProvisionState::Running);
    let n = names("d1");
    let creates: Vec<String> = rig
        .cluster
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("create"))
        .collect();
    assert_eq!(
        creates,
        [
            format!("create secrets {}", n.config),
            format!("create secrets {}", n.enroll),
            format!("create persistentvolumeclaims {}", n.pvc),
            format!("create pods {}", n.pod),
        ]
    );
    let stored = rig.store.get("d1").unwrap().unwrap();
    assert_eq!(stored.target_ref.as_deref(), Some(n.pod.as_str()));
    let steps = &rig.store.attempts("d1").unwrap()[0].steps;
    for step in [
        "create_secrets",
        "create_volume",
        "create_pod",
        "await_pod",
        "await_link",
        "version_check",
    ] {
        assert!(steps.contains(step), "{step} in {steps}");
    }
    // The spent token is gone; config, volume and pod stay.
    assert_eq!(
        rig.cluster.names(ObjectKind::Secret),
        std::slice::from_ref(&n.config)
    );
    assert_eq!(rig.cluster.names(ObjectKind::Pod), [n.pod]);
}

#[test]
fn the_objects_are_labelled_for_their_daemon_and_the_token_is_only_in_its_secret() {
    let rig = rig();
    rig.link_when_the_pod_exists("d1", LinkOutcome::Accepted);
    rig.run("d1");
    let n = names("d1");
    let pod = rig.cluster.body(ObjectKind::Pod, &n.pod).unwrap();
    assert_eq!(pod["metadata"]["labels"][MANAGED_BY_LABEL], "micold");
    assert_eq!(pod["metadata"]["labels"][DAEMON_LABEL], "d1");
    assert!(!pod.to_string().contains("mce_fake"));
    let config = rig.cluster.body(ObjectKind::Secret, &n.config).unwrap();
    assert!(config["stringData"]["daemon.toml"]
        .as_str()
        .unwrap()
        .contains("https://link.micold.svc:7443"));
}

#[test]
fn a_denied_pod_create_names_the_cause_and_leaves_nothing_behind() {
    let rig = rig();
    rig.cluster.refuse_create(
        ObjectKind::Pod,
        ClusterError::Forbidden {
            verb: "create".into(),
            resource: "pods".into(),
        },
    );
    rig.run("d1");
    let failure = rig.failure("d1");
    assert_eq!(failure.step, Step::CreatePod);
    assert!(
        failure.reason.contains("refused to create pods"),
        "{}",
        failure.reason
    );
    rig.nothing_left();
    assert_eq!(rig.minter.revoked(), ["d1"]);
}

#[test]
fn a_quota_refusal_and_a_missing_storage_class_are_named() {
    let rig = rig();
    rig.cluster.refuse_create(
        ObjectKind::Pvc,
        ClusterError::Quota("exceeded quota: q".into()),
    );
    rig.run("quota");
    let failure = rig.failure("quota");
    assert_eq!(failure.step, Step::CreateVolume);
    assert!(failure.reason.contains("quota"), "{}", failure.reason);
    rig.nothing_left();

    rig.cluster.set_pod_status(json!({"phase": "Pending", "conditions": [{"type": "PodScheduled", "status": "False",
        "reason": "Unschedulable", "message": "0/3 nodes: pod has unbound immediate PersistentVolumeClaims"}]}));
    rig.run("class");
    let failure = rig.failure("class");
    assert_eq!(failure.step, Step::AwaitPod);
    assert!(
        failure.reason.contains("storage class"),
        "{}",
        failure.reason
    );
    rig.nothing_left();
}

#[test]
fn an_existing_object_of_the_name_is_never_adopted() {
    let rig = rig();
    let pod = names("d1").pod;
    rig.cluster.seed(ObjectKind::Pod, &pod, &[]);
    rig.run("d1");
    let failure = rig.failure("d1");
    assert_eq!(
        (
            failure.step,
            failure
                .reason
                .contains("was not created by this orchestrator")
        ),
        (Step::CreatePod, true)
    );
    // The stranger stays; what this attempt made is gone.
    assert_eq!(rig.cluster.names(ObjectKind::Pod), [pod]);
    assert_eq!(rig.cluster.names(ObjectKind::Secret), Vec::<String>::new());
    assert_eq!(rig.cluster.names(ObjectKind::Pvc), Vec::<String>::new());
}

#[test]
fn a_daemon_that_never_links_fails_at_the_link_and_is_cleaned_up() {
    let rig = rig();
    rig.run("d1");
    let failure = rig.failure("d1");
    assert_eq!(failure.step, Step::AwaitLink);
    assert!(
        failure.reason.contains("did not link"),
        "{}",
        failure.reason
    );
    rig.nothing_left();
}

#[test]
fn a_failing_clone_init_container_is_named() {
    let rig = rig();
    rig.cluster.set_pod_status(json!({"phase": "Pending", "initContainerStatuses": [
        {"name": "clone", "state": {"terminated": {"exitCode": 128, "message": "fatal: repository not found"}}}]}));
    rig.run("d1");
    assert!(rig.failure("d1").reason.contains("could not be cloned"));
    rig.nothing_left();
}

#[test]
fn the_kind_is_not_offered_without_the_chart_switch_or_a_service_account_token() {
    assert_eq!(availability(Some("sessions"), true), Availability::Offered);
    for off in [
        availability(None, true),
        availability(Some("sessions"), false),
    ] {
        assert!(matches!(off, Availability::Unavailable(_)), "{off:?}");
    }
    let rig = rig_with(availability(Some("sessions"), false));
    rig.store.insert(&row("d1")).unwrap();
    let refused = rig.rt.block_on(rig.supervisor.start("d1"));
    assert!(
        matches!(refused, Err(Refusal::Unavailable(_))),
        "{refused:?}"
    );
    assert_eq!(rig.cluster.calls(), Vec::<String>::new());
}

/// #3074 T008 (story 1, scenario 9): a restart cut the start off after it made the pod.
#[test]
fn a_pod_left_by_a_start_that_was_cut_off_is_replaced() {
    let rig = rig();
    let name = names("d1").pod;
    let ours = labels("d1");
    let ours: Vec<(&str, &str)> = ours.iter().map(|(k, v)| (k.as_ref(), v.as_ref())).collect();
    rig.cluster.seed(ObjectKind::Pod, &name, &ours);
    rig.link_when_the_pod_exists("d1", LinkOutcome::Accepted);
    assert_eq!(rig.run("d1"), ProvisionState::Running);
    let calls = rig.cluster.calls();
    let deleted = calls
        .iter()
        .filter(|c| **c == format!("delete pods {name}"));
    assert_eq!(deleted.count(), 1, "{calls:?}");
}

/// #3074 T008 (FR-027): the volume holds the only certificate the daemon will ever have.
#[test]
fn a_start_by_itself_deletes_no_volume_of_a_daemon_that_enrolled() {
    let rig = rig();
    rig.store.insert(&row("d1")).unwrap();
    rig.minter.has_enrolled("d1");
    rig.has_a_volume("d1");
    for attempt in 1..=2 {
        rig.again_by_itself("d1");
        assert_eq!(rig.failure("d1").step, Step::AwaitLink, "attempt {attempt}");
        assert_eq!(rig.cluster.names(ObjectKind::Pvc), [names("d1").pvc]);
    }
    let calls = rig.cluster.calls();
    let volume = names("d1").pvc;
    let gone = calls
        .iter()
        .any(|c| c.starts_with("delete") && c.contains(&volume));
    assert!(!gone, "{calls:?}");
}

/// #3074 T014 (FR-011, FR-015): the install names no image, and the row says what to set.
#[test]
fn a_start_without_an_image_fails_and_names_the_setting() {
    let rig = rig();
    let mut row = row("d1");
    let KindSettings::Kubernetes(settings) = &mut row.settings;
    settings.image = String::new();
    rig.store.insert(&row).unwrap();
    rig.again_by_itself("d1");
    let failure = rig.failure("d1");
    assert!(
        failure.reason.contains("MICOLD_PROVISION_POD_IMAGE"),
        "{failure:?}"
    );
    rig.nothing_left();
}

/// #3074 T008: a volume of a daemon that never enrolled holds nothing, and a wrong storage class
/// must not outlive the setting that named it.
#[test]
fn a_start_by_itself_of_a_daemon_that_never_enrolled_leaves_nothing_behind() {
    let rig = rig();
    rig.store.insert(&row("d1")).unwrap();
    rig.again_by_itself("d1");
    assert_eq!(rig.failure("d1").step, Step::AwaitLink);
    rig.nothing_left();
}

/// #3074 (FR-008, spec *Terms*): an id enrolls once, so a daemon whose volume is gone or holds no
/// certificate can never link again. The start says so instead of trying for ever.
#[test]
fn a_start_of_an_enrolled_daemon_without_its_volume_says_that_it_is_lost() {
    let rig = rig();
    for by_itself in [true, false] {
        let id = format!("gone-{by_itself}");
        rig.minter.has_enrolled(&id);
        if by_itself {
            rig.store.insert(&row(&id)).unwrap();
            rig.again_by_itself(&id);
        } else {
            rig.run(&id);
        }
        assert_eq!(rig.failure(&id).cause, "volume_replaced", "{id}");
        rig.nothing_left();
    }

    rig.store.insert(&row("emptied")).unwrap();
    rig.minter.has_enrolled("emptied");
    rig.has_a_volume("emptied");
    rig.cluster
        .set_pod_status(json!({"phase": "Pending", "initContainerStatuses": [
        {"name": "identity", "state": {"terminated": {"exitCode": 1,
            "message": "the volume holds no certificate of this daemon"}}}]}));
    rig.again_by_itself("emptied");
    let failure = rig.failure("emptied");
    assert_eq!(
        (failure.step, failure.cause.as_str()),
        (Step::AwaitPod, "volume_replaced")
    );
    assert_eq!(rig.cluster.names(ObjectKind::Pvc), [names("emptied").pvc]);
}

/// #3074 (FR-013): the daemon of a pod that is being deleted may dial once more, and does not run.
#[test]
fn a_pod_that_is_being_deleted_may_not_run() {
    let rig = rig();
    let may_run = || rig.rt.block_on(rig.target.may_run(&row("d1")));
    assert!(!may_run(), "none is there");
    let ours = labels("d1");
    let ours: Vec<(&str, &str)> = ours.iter().map(|(k, v)| (k.as_ref(), v.as_ref())).collect();
    let pod = names("d1").pod;
    rig.cluster.seed(ObjectKind::Pod, &pod, &ours);
    assert!(may_run());
    rig.cluster.set_deleting(ObjectKind::Pod, &pod);
    assert!(!may_run());
    rig.cluster.set_unreachable(true);
    assert!(may_run(), "the cluster does not say");
}
