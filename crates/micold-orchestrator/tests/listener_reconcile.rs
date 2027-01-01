//! The listener's executor against `FakeCluster` and the in-memory store (#2689, plan Testing;
//! #2794 M1): create a Deployment, a killed pod replaced by Kubernetes alone, worker left alone,
//! two listeners make one Deployment, delete while the listener is down then resumed, retention
//! `keep`, suspend as replicas 0 then resume on the same claim, token endpoint unavailable then
//! available, already enrolled builds no enrol Secret, a #2689 bare pod migrated. #2794 M2: a
//! template edit rolls the pod out, unchanged inputs roll nothing, `rolloutConcurrency` paces a
//! rollout and a failed one holds the queue, a storage change is reported, not rolled out. #2996
//! M2: a worker's pod waits at its gate for the project's values, which never touch a running one.

#[path = "../../micold-core/tests/support/log_capture.rs"]
mod log_capture;
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use micold_core::fleet::daemon_instance::worker_settings::source_hash;
use micold_core::fleet::daemon_instance::{
    AppliedSettings, DaemonInstanceSpec, DaemonInstanceStatus, DaemonTemplateSpec, EndReason,
    ParentRef, Phase, Reason, Retention, Role, TemplateEnv, TemplateRef, WorkerSettingsRef,
    WorkerSettingsSpec,
};
use micold_core::fleet::worker_file::WorkerFile;
use micold_orchestrator::fleet::listener::executor::Executor;
use micold_orchestrator::fleet::listener::lease::{
    try_lead, LeaseApi, LeaseRecord, MemoryLease, DURATION_SECS,
};
use micold_orchestrator::fleet::listener::run::Listener;
use micold_orchestrator::fleet::listener::store::{
    InstanceObject, InstanceStore, MemoryStore, TemplateObject,
};
use micold_orchestrator::fleet::listener::token_client::{TokenAnswer, TokenSource, Unavailable};
use micold_orchestrator::fleet::listener::ListenerConfig;
use micold_orchestrator::fleet::provisioning::cluster::{Cluster, ObjectKind};
use micold_orchestrator::fleet::provisioning::fake_cluster::FakeCluster;
use serde_json::{json, Value};

#[derive(Default)]
struct Tokens {
    down: Mutex<bool>,
    enrolled: Mutex<bool>,
    /// The daemons asked for on a volume just made new.
    on_new_volume: Mutex<Vec<String>>,
}

impl TokenSource for Tokens {
    fn enrollment<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<TokenAnswer, Unavailable>> {
        let answer = if *self.down.lock().unwrap() {
            Err(Unavailable)
        } else if *self.enrolled.lock().unwrap() {
            Ok(TokenAnswer::AlreadyEnrolled)
        } else {
            Ok(TokenAnswer::Grant {
                enroll_url: "https://orch:8443".into(),
                ca_sha256: "ab".repeat(32),
                token: "secret-token-value".into(),
            })
        };
        Box::pin(async move { answer })
    }

    fn enrollment_on_new_volume<'a>(
        &'a self,
        daemon_id: &'a str,
    ) -> BoxFuture<'a, Result<TokenAnswer, Unavailable>> {
        self.on_new_volume
            .lock()
            .unwrap()
            .push(daemon_id.to_owned());
        self.enrollment(daemon_id)
    }
}

struct World {
    store: Arc<MemoryStore>,
    cluster: Arc<FakeCluster>,
    tokens: Arc<Tokens>,
    exec: Executor,
}

fn template(retention: Retention) -> DaemonTemplateSpec {
    let mut t: DaemonTemplateSpec = serde_json::from_value(json!({
        "image": "micold-daemon:local",
        "roles": {
            "coordinator": {"cpu": {"requests": "250m"}, "memory": {"requests": "256Mi"}},
            "worker": {"cpu": {"requests": "100m"}, "memory": {"requests": "128Mi"}}
        },
        "storage": {"size": "1Gi"},
        "maxInstances": 2
    }))
    .unwrap();
    t.storage.retention = retention;
    t
}

fn world(retention: Retention) -> World {
    let store = Arc::new(MemoryStore::default());
    store.put_template("default", 1, template(retention));
    let cluster = Arc::new(FakeCluster::new());
    let tokens = Arc::new(Tokens::default());
    let exec = executor(&store, &cluster, &tokens);
    World {
        store,
        cluster,
        tokens,
        exec,
    }
}

fn executor(
    store: &Arc<MemoryStore>,
    cluster: &Arc<FakeCluster>,
    tokens: &Arc<Tokens>,
) -> Executor {
    Executor {
        store: store.clone(),
        cluster: cluster.clone(),
        tokens: tokens.clone(),
        namespace: "sessions".into(),
        advertise_url: "https://orch-link:7000".into(),
        enroll_url: "https://orch-enroll:8444/v1/enroll".into(),
        helper_image: "alpine/git".into(),
        volumes_persist: false,
        wall_secs: || 1_700_000_000,
    }
}

fn coordinator(id: &str) -> DaemonInstanceSpec {
    DaemonInstanceSpec {
        template_ref: TemplateRef {
            name: "default".into(),
        },
        role: Role::Coordinator,
        parent: None,
        daemon_id: id.into(),
        display_name: format!("coord {id}"),
        worker_settings_ref: None,
        suspended: false,
        keep_last_size: false,
    }
}

impl World {
    async fn passes(&self, n: usize) {
        for _ in 0..n {
            self.exec.reconcile_all().await.unwrap();
        }
    }

    fn phase(&self, name: &str) -> Option<(Phase, Option<Reason>)> {
        let status = self.store.get(name)?.status?;
        Some((status.phase, status.reason))
    }

    fn has(&self, kind: ObjectKind, name: &str) -> bool {
        self.cluster.names(kind).iter().any(|n| n == name)
    }

    /// The pods the fake Deployment controller made for `deployment`.
    fn pods_of(&self, deployment: &str) -> Vec<String> {
        let prefix = format!("{deployment}-rs-");
        self.cluster
            .names(ObjectKind::Pod)
            .into_iter()
            .filter(|n| n.starts_with(&prefix))
            .collect()
    }

    /// The calls that start with `prefix`.
    fn count(&self, prefix: &str) -> usize {
        self.cluster
            .calls()
            .iter()
            .filter(|c| c.starts_with(prefix))
            .count()
    }

    /// The listener's writes to the cluster so far.
    fn writes(&self) -> Vec<String> {
        self.cluster
            .calls()
            .into_iter()
            .filter(|c| !c.starts_with("get ") && !c.starts_with("list "))
            .collect()
    }
}

#[tokio::test]
async fn an_instance_gets_secrets_volume_and_a_deployment_and_becomes_ready() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    assert!(w.has(ObjectKind::Deployment, "micold-d1"));
    assert!(!w.has(ObjectKind::Pod, "micold-d1"), "no bare pod");
    assert_eq!(w.count("create pods"), 0, "{:?}", w.cluster.calls());
    assert!(w.has(ObjectKind::Pvc, "micold-d1-data"));
    assert!(w.has(ObjectKind::Secret, "micold-d1-config"));
    assert!(w.has(ObjectKind::Secret, "micold-d1-enroll"));
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    let deployment = w.cluster.body(ObjectKind::Deployment, "micold-d1").unwrap();
    assert_eq!(
        deployment["metadata"]["labels"]["micold.dev/instance"],
        "micold-d1"
    );
    assert_eq!(
        deployment["metadata"]["ownerReferences"][0]["kind"],
        "DaemonInstance"
    );
    assert_eq!(deployment["spec"]["replicas"], 1);
    assert_eq!(deployment["spec"]["strategy"]["type"], "Recreate");
    assert_eq!(
        deployment["spec"]["template"]["metadata"]["labels"]["micold.dev/instance"],
        "micold-d1"
    );
    let pods = w.pods_of("micold-d1");
    assert_eq!(pods.len(), 1, "{pods:?}");
    let status = w.store.get(&name).unwrap().status.unwrap();
    assert_eq!(status.workload_name.as_deref(), Some("micold-d1"));
    assert_eq!(status.pod_name.as_deref(), Some(pods[0].as_str()));
    let status = serde_json::to_string(&status).unwrap();
    assert!(!status.contains("secret-token-value"), "FR-012: {status}");
}

/// #2722: the template's env reaches the daemon container, after the pod builder's own variables.
#[tokio::test]
async fn the_template_env_reaches_the_daemon_container() {
    let w = world(Retention::Delete);
    let mut t = template(Retention::Delete);
    t.env = vec![TemplateEnv {
        name: "MICOLD_GITHUB_API_URL".into(),
        value: "http://fake-github:8080".into(),
    }];
    w.store.put_template("default", 2, t);
    w.store.create(coordinator("d1"));
    w.passes(2).await;
    let deployment = w.cluster.body(ObjectKind::Deployment, "micold-d1").unwrap();
    let daemon = deployment["spec"]["template"]["spec"]["containers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "daemon")
        .unwrap();
    let env: Vec<(String, String)> = daemon["env"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["name"].as_str().unwrap().into(),
                v["value"].as_str().unwrap_or_default().into(),
            )
        })
        .collect();
    assert!(env.iter().any(|(n, _)| n == "HOME"), "{env:?}");
    assert_eq!(
        env.last(),
        Some(&(
            "MICOLD_GITHUB_API_URL".into(),
            "http://fake-github:8080".into()
        ))
    );
}

#[tokio::test]
async fn a_killed_pod_is_replaced_by_kubernetes_without_a_listener_action() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    let old = w.pods_of("micold-d1");
    assert_eq!(old.len(), 1);
    let before = w.writes().len();
    w.cluster
        .delete(ObjectKind::Pod, &old[0], None)
        .await
        .unwrap();
    w.passes(2).await;
    let now = w.pods_of("micold-d1");
    assert_eq!(now.len(), 1);
    assert_ne!(now, old);
    assert_eq!(
        w.writes()[before..],
        [format!("delete pods {}", old[0])],
        "the test's delete only"
    );
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    assert_eq!(
        w.store.get(&name).unwrap().status.unwrap().pod_name,
        Some(now[0].clone())
    );
}

/// #2794 B2: a killed pod terminates while its replacement starts; the status names the live pod,
/// not the terminating one, even when that one is listed first.
#[tokio::test]
async fn the_status_names_the_live_pod_not_a_terminating_one() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    let live = w.pods_of("micold-d1");
    let ours = [
        ("micold.dev/instance", "micold-d1"),
        ("micold.dev/daemon", "d1"),
    ];
    w.cluster.seed(ObjectKind::Pod, "micold-d1-a-killed", &ours);
    w.cluster
        .set_deleting(ObjectKind::Pod, "micold-d1-a-killed");
    w.passes(1).await;
    assert_eq!(
        w.store.get(&name).unwrap().status.unwrap().pod_name,
        Some(live[0].clone())
    );
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
}

#[tokio::test]
async fn a_deleted_deployment_is_applied_again_on_the_same_volume() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    w.cluster
        .delete(ObjectKind::Deployment, "micold-d1", None)
        .await
        .unwrap();
    w.passes(2).await;
    assert!(w.has(ObjectKind::Deployment, "micold-d1"));
    assert_eq!(w.pods_of("micold-d1").len(), 1);
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    assert_eq!(
        w.count("create persistentvolumeclaims"),
        1,
        "{:?}",
        w.cluster.calls()
    );
}

/// #2460 C7 under #2794: the pod and its claim deleted together. The Deployment's replacement pod
/// would hold the `Terminating` claim forever and bring the daemon back on its old area; the
/// listener drops the workload instead, waits for the claim to go and makes the instance again on a
/// new, empty claim, as the bare-pod listener did, so the orchestrator sees the area lost.
#[tokio::test]
async fn a_claim_deleted_with_its_pod_is_made_again_empty_not_held_by_the_new_pod() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    let claim_uid = |w: &World| {
        futures_util::FutureExt::now_or_never(w.cluster.get(ObjectKind::Pvc, "micold-d1-data"))
            .unwrap()
            .unwrap()
            .map(|v| (v.uid, v.deleting))
    };
    let (old_uid, _) = claim_uid(&w).unwrap();
    let old_pods = w.pods_of("micold-d1");
    w.cluster
        .delete(ObjectKind::Pod, &old_pods[0], None)
        .await
        .unwrap();
    w.cluster
        .delete(ObjectKind::Pvc, "micold-d1-data", None)
        .await
        .unwrap();
    assert_eq!(
        claim_uid(&w),
        Some((old_uid.clone(), true)),
        "the replacement pod holds the deleted claim"
    );
    w.passes(4).await;
    let (new_uid, deleting) = claim_uid(&w).expect("a claim");
    assert!(
        new_uid != old_uid && !deleting,
        "a new claim: {:?}",
        w.cluster.calls()
    );
    let pods = w.pods_of("micold-d1");
    assert_eq!(pods.len(), 1, "{pods:?}");
    assert!(!old_pods.contains(&pods[0]));
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
}

/// #2806: an enrolled daemon's claim made again is empty, so its certificate is gone and a pod
/// built without enrolment would crash for ever. The orchestrator is told the volume is new, and no
/// workload is made on it.
#[tokio::test]
async fn an_enrolled_daemons_replaced_volume_makes_no_pod_that_cannot_enrol() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    assert!(
        w.tokens.on_new_volume.lock().unwrap().len() == 1,
        "first creation"
    );
    *w.tokens.enrolled.lock().unwrap() = true;
    let old_pods = w.pods_of("micold-d1");
    w.cluster
        .delete(ObjectKind::Pod, &old_pods[0], None)
        .await
        .unwrap();
    w.cluster
        .delete(ObjectKind::Pvc, "micold-d1-data", None)
        .await
        .unwrap();
    w.passes(4).await;
    assert!(
        w.tokens.on_new_volume.lock().unwrap().len() >= 2,
        "the orchestrator was told the volume is new"
    );
    assert!(
        !w.has(ObjectKind::Deployment, "micold-d1"),
        "no pod on an empty volume"
    );
    assert_eq!(
        w.phase(&name),
        Some((Phase::Pending, Some(Reason::EnrollmentTokenUnavailable)))
    );
}

/// BUG-2829: where claims keep their directory (the local stack), an enrolled daemon's claim made again
/// is not reported as an emptied volume: the pod is made without a token and its identity init
/// container decides.
#[tokio::test]
async fn where_volumes_persist_a_claim_made_again_is_no_replaced_volume() {
    let w = world(Retention::Delete);
    let exec = Executor {
        volumes_persist: true,
        ..executor(&w.store, &w.cluster, &w.tokens)
    };
    let name = w.store.create(coordinator("d1"));
    for _ in 0..2 {
        exec.reconcile_all().await.unwrap();
    }
    assert!(w.tokens.on_new_volume.lock().unwrap().is_empty());
    *w.tokens.enrolled.lock().unwrap() = true;
    let old_pods = w.pods_of("micold-d1");
    w.cluster
        .delete(ObjectKind::Pod, &old_pods[0], None)
        .await
        .unwrap();
    w.cluster
        .delete(ObjectKind::Pvc, "micold-d1-data", None)
        .await
        .unwrap();
    for _ in 0..4 {
        exec.reconcile_all().await.unwrap();
    }
    assert!(w.tokens.on_new_volume.lock().unwrap().is_empty());
    assert!(
        w.has(ObjectKind::Pvc, "micold-d1-data"),
        "the claim is made again"
    );
    assert!(w.has(ObjectKind::Deployment, "micold-d1"));
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
}

/// A claim gone while its Deployment stays (the pod could never start again): made again empty.
#[tokio::test]
async fn a_missing_claim_under_a_workload_is_made_again() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    w.store.suspend(&name, true);
    w.passes(2).await;
    w.cluster
        .delete(ObjectKind::Pvc, "micold-d1-data", None)
        .await
        .unwrap();
    assert!(!w.has(ObjectKind::Pvc, "micold-d1-data"));
    w.store.suspend(&name, false);
    w.passes(4).await;
    assert!(w.has(ObjectKind::Pvc, "micold-d1-data"));
    assert_eq!(w.pods_of("micold-d1").len(), 1);
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
}

#[tokio::test]
async fn a_failing_pod_is_reported_and_left_to_kubernetes() {
    let w = world(Retention::Delete);
    w.cluster
        .set_pod_status(json!({"phase": "Pending", "containerStatuses": [
        {"name": "daemon", "state": {"waiting": {"reason": "ImagePullBackOff"}}}]}));
    let name = w.store.create(coordinator("d1"));
    w.passes(4).await;
    assert_eq!(
        w.phase(&name),
        Some((Phase::Starting, Some(Reason::ImagePull)))
    );
    assert_eq!(w.count("delete "), 0, "{:?}", w.cluster.calls());
    assert_eq!(w.count("create deployments"), 1);
    assert_eq!(w.store.get(&name).unwrap().status.unwrap().attempts, 0);
}

/// #2915 R4: a pod that no node takes, one whose claim is not bound and one the quota refuses say
/// so at once, in the cluster's words, and a pod that is placed says nothing.
#[tokio::test]
async fn the_status_says_at_once_why_the_pod_has_no_node() {
    let said = |w: &World, name: &str| {
        let status = w.store.get(name).unwrap().status.unwrap();
        (status.reason, status.message)
    };
    for (message, reason) in [
        (
            "0/1 nodes are available: 1 Insufficient memory.",
            Reason::Unschedulable,
        ),
        (
            "0/1 nodes are available: pod has unbound immediate PersistentVolumeClaims.",
            Reason::StorageFailed,
        ),
    ] {
        let w = world(Retention::Delete);
        w.cluster
            .set_pod_status(json!({"phase": "Pending", "conditions": [{
            "type": "PodScheduled", "status": "False", "reason": "Unschedulable",
            "message": message}]}));
        let name = w.store.create(coordinator("d1"));
        w.passes(2).await;
        assert_eq!(said(&w, &name), (Some(reason), Some(message.to_owned())));
    }
    let w = world(Retention::Delete);
    let quota = "pods \"micold-d1-1\" is forbidden: exceeded quota: sessions, requested: pods=1";
    w.cluster.refuse_pods(Some(quota));
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    let want = (Some(Reason::QuotaExceeded), Some(quota.to_owned()));
    assert_eq!(said(&w, &name), want);
    w.cluster.refuse_pods(None);
    w.passes(2).await;
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
}

#[tokio::test]
async fn a_bare_pod_of_2689_migrates_to_a_deployment_on_its_claim() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    let ours = [
        ("micold.dev/instance", "micold-d1"),
        ("micold.dev/daemon", "d1"),
    ];
    w.cluster.seed(ObjectKind::Pod, "micold-d1", &ours);
    w.cluster.seed(ObjectKind::Pvc, "micold-d1-data", &ours);
    w.cluster
        .seed(ObjectKind::Secret, "micold-d1-config", &ours);
    let m7 = DaemonInstanceStatus {
        pod_name: Some("micold-d1".into()),
        ..DaemonInstanceStatus::new(Phase::Ready)
    };
    w.store.set_status(&name, &m7).await.unwrap();
    w.store.set_finalizer(&name, true).await.unwrap();
    w.passes(3).await;
    assert!(!w.has(ObjectKind::Pod, "micold-d1"), "the bare pod is gone");
    assert!(w.has(ObjectKind::Deployment, "micold-d1"));
    assert_eq!(w.pods_of("micold-d1").len(), 1);
    assert_eq!(w.count("create persistentvolumeclaims"), 0, "claim reused");
    let calls = w.cluster.calls();
    let at = |c: &str| calls.iter().position(|x| x == c);
    assert!(
        at("delete pods micold-d1") < at("create deployments micold-d1"),
        "the bare pod goes first: {calls:?}"
    );
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    let before = w.count("delete pods micold-d1");
    w.passes(2).await;
    assert_eq!(w.count("delete pods micold-d1"), before, "once");
    assert_eq!(w.count("create deployments"), 1);
}

/// #2915 FR-001, FR-003: a worker instance is made like a coordinator's, with the template's worker
/// limits, also one an older listener left as not supported, and released with all it has.
#[tokio::test]
async fn a_worker_gets_a_pod_with_the_worker_limits_and_leaves_nothing() {
    let w = world(Retention::Delete);
    let mut spec = coordinator("w1");
    spec.role = Role::Worker;
    spec.parent = Some(ParentRef {
        name: "coordinator-c1".into(),
    });
    let name = w.store.create(spec);
    let older = DaemonInstanceStatus::new(Phase::Pending).with_reason(Reason::Unsupported);
    w.store.set_status(&name, &older).await.unwrap();
    w.passes(4).await;
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    assert_eq!(w.pods_of("micold-w1").len(), 1);
    let spec = &pod_template(&w, "micold-w1")["spec"];
    let limits = &spec["containers"][0]["resources"]["limits"];
    let bytes = limits["memory"].to_string();
    assert!(
        bytes.contains("134217728") || bytes.contains("128Mi"),
        "{limits}"
    );
    assert_eq!(limits["cpu"], "100m", "{limits}");
    assert!(w.has(ObjectKind::Pvc, "micold-w1-data"));

    w.store.delete(&name);
    w.passes(3).await;
    assert!(w.store.get(&name).is_none());
    for kind in [
        ObjectKind::Deployment,
        ObjectKind::Pod,
        ObjectKind::Pvc,
        ObjectKind::Secret,
    ] {
        assert!(w.cluster.names(kind).is_empty(), "{kind:?} left");
    }
}

/// #2915 FR-022, FR-024: a worker's pod that is deleted comes back on its claim; with the claim
/// gone too nothing is made again, and the instance says that the volume is gone.
#[tokio::test]
async fn a_worker_is_made_again_on_its_claim_and_never_on_an_empty_one() {
    let w = world(Retention::Delete);
    let mut spec = coordinator("w1");
    spec.role = Role::Worker;
    let name = w.store.create(spec);
    w.passes(3).await;
    let claim_uid = |w: &World| {
        futures_util::FutureExt::now_or_never(w.cluster.get(ObjectKind::Pvc, "micold-w1-data"))
            .unwrap()
            .unwrap()
            .map(|v| v.uid)
    };
    let (old_claim, old_pods) = (claim_uid(&w), w.pods_of("micold-w1"));
    let delete = |kind, name: String| {
        let cluster = Arc::clone(&w.cluster);
        async move { cluster.delete(kind, &name, None).await.unwrap() }
    };
    delete(ObjectKind::Pod, old_pods[0].clone()).await;
    w.passes(3).await;
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    assert_eq!(claim_uid(&w), old_claim, "the same volume");
    let pods = w.pods_of("micold-w1");
    assert!(pods.len() == 1 && pods != old_pods, "{pods:?}");

    delete(ObjectKind::Pod, pods[0].clone()).await;
    delete(ObjectKind::Pvc, "micold-w1-data".into()).await;
    w.passes(4).await;
    assert_eq!(
        w.phase(&name),
        Some((Phase::Failed, Some(Reason::IdentityMissing)))
    );
    let status = status_of(&w, &name);
    assert_eq!(status.message.as_deref(), Some("the volume is gone"));
    assert!(!w.has(ObjectKind::Deployment, "micold-w1"));
    assert!(w.pods_of("micold-w1").is_empty());
    assert_ne!(claim_uid(&w), old_claim, "its claim is let go");
    assert_eq!(w.count("create persistentvolumeclaims"), 1);
}

#[tokio::test]
async fn two_listeners_over_one_store_make_one_deployment() {
    let w = world(Retention::Delete);
    let second = executor(&w.store, &w.cluster, &w.tokens);
    let lease = MemoryLease::default();
    w.store.create(coordinator("d1"));
    for t in 0..4 {
        for (who, exec) in [("a", &w.exec), ("b", &second)] {
            if try_lead(&lease, who, 100 + t).await {
                exec.reconcile_all().await.unwrap();
            }
        }
    }
    assert_eq!(lease.holder().as_deref(), Some("a"));
    assert_eq!(w.count("create deployments"), 1);
    assert_eq!(w.pods_of("micold-d1").len(), 1);
}

#[tokio::test]
async fn delete_while_the_listener_is_down_is_finished_when_it_resumes() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    w.store.delete(&name);
    assert!(w.store.get(&name).is_some(), "the finalizer holds it");
    w.passes(3).await;
    assert!(w.store.get(&name).is_none());
    for kind in [
        ObjectKind::Deployment,
        ObjectKind::Pod,
        ObjectKind::Pvc,
        ObjectKind::Secret,
    ] {
        assert!(w.cluster.names(kind).is_empty(), "{kind:?} left");
    }
}

#[tokio::test]
async fn retention_keep_leaves_the_volume() {
    let w = world(Retention::Keep);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    // An owner reference would let the cluster's garbage collector delete the claim anyway.
    let claim = w.cluster.body(ObjectKind::Pvc, "micold-d1-data").unwrap();
    assert!(
        claim["metadata"]["ownerReferences"].is_null(),
        "the claim must not be owned by the instance: {claim}"
    );
    w.store.delete(&name);
    w.passes(3).await;
    assert!(w.store.get(&name).is_none());
    assert!(w.cluster.names(ObjectKind::Deployment).is_empty());
    assert!(w.cluster.names(ObjectKind::Pod).is_empty());
    assert!(w.cluster.names(ObjectKind::Secret).is_empty());
    assert!(w.has(ObjectKind::Pvc, "micold-d1-data"));
}

#[tokio::test]
async fn suspend_scales_to_zero_then_resume_reuses_the_volume() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    w.store.suspend(&name, true);
    w.passes(2).await;
    let replicas = |w: &World| {
        w.cluster.body(ObjectKind::Deployment, "micold-d1").unwrap()["spec"]["replicas"].clone()
    };
    assert_eq!(replicas(&w), 0);
    assert!(w.pods_of("micold-d1").is_empty());
    assert!(w.has(ObjectKind::Pvc, "micold-d1-data"));
    assert_eq!(w.phase(&name), Some((Phase::Suspended, None)));
    assert_eq!(w.store.get(&name).unwrap().status.unwrap().pod_name, None);
    w.store.suspend(&name, false);
    w.passes(2).await;
    assert_eq!(replicas(&w), 1);
    assert_eq!(w.pods_of("micold-d1").len(), 1);
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    assert_eq!(w.count("create persistentvolumeclaims"), 1);
    assert_eq!(w.count("create deployments"), 1);
    assert_eq!(w.count("delete "), 0, "{:?}", w.cluster.calls());
}

#[tokio::test]
async fn no_token_holds_the_instance_until_the_orchestrator_answers() {
    let w = world(Retention::Delete);
    *w.tokens.down.lock().unwrap() = true;
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    assert!(w.cluster.names(ObjectKind::Pod).is_empty());
    assert_eq!(
        w.phase(&name),
        Some((Phase::Pending, Some(Reason::EnrollmentTokenUnavailable)))
    );
    *w.tokens.down.lock().unwrap() = false;
    w.passes(2).await;
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
}

#[tokio::test]
async fn an_enrolled_daemon_gets_no_enrol_secret() {
    let w = world(Retention::Delete);
    w.store.create(coordinator("d1"));
    w.passes(2).await;
    let first = pod_template(&w, "micold-d1");
    assert!(
        !first["spec"]["initContainers"].is_null(),
        "first start enrols"
    );
    // Enrolled by now, its claim kept: the Deployment made again runs it without enrolment.
    *w.tokens.enrolled.lock().unwrap() = true;
    w.cluster
        .delete(ObjectKind::Deployment, "micold-d1", None)
        .await
        .unwrap();
    w.passes(2).await;
    assert!(w.has(ObjectKind::Deployment, "micold-d1"));
    let again = pod_template(&w, "micold-d1");
    assert!(
        again["spec"]["initContainers"]
            .as_array()
            .is_none_or(|c| c.iter().all(|i| i["name"] != "enroll")),
        "no enrol init container: {again}"
    );
}

#[tokio::test]
async fn max_instances_holds_the_third() {
    let w = world(Retention::Delete);
    for id in ["d1", "d2", "d3"] {
        w.store.create(coordinator(id));
        w.passes(1).await;
    }
    w.passes(1).await;
    assert_eq!(
        w.phase("micold-d3"),
        Some((Phase::Pending, Some(Reason::TemplateFull)))
    );
    assert_eq!(w.cluster.names(ObjectKind::Deployment).len(), 2);
    // Its place is free once another instance is gone.
    w.store.delete("micold-d2");
    w.passes(4).await;
    assert_eq!(w.phase("micold-d3"), Some((Phase::Ready, None)));
    assert_eq!(w.pods_of("micold-d3").len(), 1);
}

fn replica(w: &World, lease: &Arc<MemoryLease>, who: &str) -> Listener {
    Listener {
        exec: executor(&w.store, &w.cluster, &w.tokens),
        lease: lease.clone(),
        identity: who.into(),
        wake: Arc::new(tokio::sync::Notify::new()),
    }
}

#[tokio::test]
async fn only_the_lease_holder_steps_a_pass_and_a_leader_not_due_only_renews() {
    let w = world(Retention::Delete);
    let lease = Arc::new(MemoryLease::default());
    let (a, b) = (replica(&w, &lease, "a"), replica(&w, &lease, "b"));
    w.store.create(coordinator("d1"));
    assert_eq!(a.step(100, false).await, Some(None));
    assert!(w.cluster.calls().is_empty(), "not due: no pass");
    assert_eq!(b.step(101, true).await, None, "follower");
    assert!(
        w.cluster.calls().is_empty(),
        "a follower reconciles nothing"
    );
    assert!(a.step(102, true).await.is_some_and(|next| next.is_some()));
    assert!(w.has(ObjectKind::Pod, "micold-daemon-d1") || !w.cluster.calls().is_empty());
    // a stops renewing: b takes over after the lease duration.
    assert_eq!(
        b.step(102 + DURATION_SECS, true).await.map(|_| ()),
        Some(())
    );
    assert_eq!(lease.holder().as_deref(), Some("b"));
}

#[test]
fn listener_config_names_every_missing_variable() {
    let err =
        ListenerConfig::from_env(&|k| (k == "POD_NAME").then(|| "l-0".to_owned())).unwrap_err();
    for key in [
        "MICOLD_LISTENER_NAMESPACE",
        "MICOLD_LISTENER_ADVERTISE_URL",
        "MICOLD_LISTENER_HELPER_IMAGE",
        "MICOLD_LISTENER_ORCHESTRATOR_URL",
        "MICOLD_LISTENER_CREDENTIAL_FILE",
    ] {
        assert!(err.contains(key), "{err}");
    }
    assert!(!err.contains("POD_NAME"), "{err}");
}

#[test]
fn listener_config_defaults_the_lease_name() {
    let config = ListenerConfig::from_env(&|k| Some(format!("v-{k}"))).unwrap();
    assert_eq!(config.lease, "v-MICOLD_LISTENER_LEASE");
    let config = ListenerConfig::from_env(&|k| {
        (k != "MICOLD_LISTENER_LEASE" && k != "MICOLD_LISTENER_CA_FILE").then(|| "x".to_owned())
    })
    .unwrap();
    assert_eq!(config.lease, "micold-listener");
    assert_eq!(config.ca_file, None);
    assert!(!config.volumes_persist);
    let config = ListenerConfig::from_env(&|k| {
        Some(
            if k == "MICOLD_LISTENER_VOLUMES_PERSIST" {
                "true"
            } else {
                "x"
            }
            .to_owned(),
        )
    })
    .unwrap();
    assert!(config.volumes_persist);
}

/// A store whose finalizer write fails for one instance.
struct FailingFor {
    inner: Arc<MemoryStore>,
    name: String,
}

impl InstanceStore for FailingFor {
    fn instances(&self) -> BoxFuture<'_, Result<Vec<InstanceObject>, String>> {
        self.inner.instances()
    }
    fn templates(&self) -> BoxFuture<'_, Result<Vec<TemplateObject>, String>> {
        self.inner.templates()
    }
    fn worker_settings<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<Option<WorkerSettingsSpec>, String>> {
        self.inner.worker_settings(name)
    }
    fn set_status<'a>(
        &'a self,
        name: &'a str,
        status: &'a DaemonInstanceStatus,
    ) -> BoxFuture<'a, Result<(), String>> {
        self.inner.set_status(name, status)
    }
    fn set_finalizer<'a>(&'a self, name: &'a str, on: bool) -> BoxFuture<'a, Result<(), String>> {
        if name == self.name {
            return Box::pin(async { Err("refused".to_owned()) });
        }
        self.inner.set_finalizer(name, on)
    }
}

#[tokio::test]
async fn one_failing_instance_does_not_stop_the_pass_for_the_others() {
    let w = world(Retention::Delete);
    let bad = w.store.create(coordinator("d1"));
    w.store.create(coordinator("d2"));
    let exec = Executor {
        store: Arc::new(FailingFor {
            inner: w.store.clone(),
            name: bad,
        }),
        ..executor(&w.store, &w.cluster, &w.tokens)
    };
    for _ in 0..2 {
        let next = exec.reconcile_all().await.unwrap();
        assert!(next <= std::time::Duration::from_secs(5), "{next:?}");
    }
    assert!(w.has(ObjectKind::Deployment, "micold-d2"));
    assert!(!w.has(ObjectKind::Deployment, "micold-d1"));
}

/// A lease that lets `puts` writes through, then refuses every write (another replica took it).
struct LosingLease {
    inner: MemoryLease,
    puts: Mutex<u32>,
}

impl LeaseApi for LosingLease {
    fn get(&self) -> BoxFuture<'_, Result<Option<LeaseRecord>, String>> {
        self.inner.get()
    }
    fn put<'a>(&'a self, record: &'a LeaseRecord) -> BoxFuture<'a, Result<(), String>> {
        let mut left = self.puts.lock().unwrap();
        if *left == 0 {
            return Box::pin(async { Err("conflict".to_owned()) });
        }
        *left -= 1;
        self.inner.put(record)
    }
}

#[tokio::test]
async fn a_leader_that_loses_the_lease_mid_pass_stops_reconciling() {
    let w = world(Retention::Delete);
    w.store.create(coordinator("d1"));
    w.store.create(coordinator("d2"));
    let lease: Arc<dyn LeaseApi> = Arc::new(LosingLease {
        inner: MemoryLease::default(),
        puts: Mutex::new(1),
    });
    let listener = Listener {
        exec: executor(&w.store, &w.cluster, &w.tokens),
        lease,
        identity: "a".into(),
        wake: Arc::new(tokio::sync::Notify::new()),
    };
    assert_eq!(listener.step(100, true).await, None, "lost mid-pass");
    assert!(w.store.get("micold-d1").unwrap().has_finalizer);
    assert!(
        !w.store.get("micold-d2").unwrap().has_finalizer,
        "nothing after the lease is lost"
    );
}

#[tokio::test]
async fn a_deployment_of_the_same_name_owned_by_something_else_is_a_name_clash() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.cluster.seed(
        ObjectKind::Deployment,
        "micold-d1",
        &[("app", "someone-else")],
    );
    w.cluster
        .seed(ObjectKind::Pod, "micold-d1", &[("app", "someone-else")]);
    w.passes(2).await;
    assert_eq!(
        w.phase(&name),
        Some((Phase::Pending, Some(Reason::NameClash)))
    );
    assert_eq!(w.count("patch "), 0);
    assert!(
        w.has(ObjectKind::Pod, "micold-d1"),
        "someone else's pod is not a bare pod of ours"
    );
}

#[tokio::test]
async fn a_secret_of_the_same_name_owned_by_something_else_is_kept_and_a_name_clash() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.cluster.seed(
        ObjectKind::Secret,
        "micold-d1-config",
        &[("app", "someone-else")],
    );
    w.passes(2).await;
    assert_eq!(
        w.phase(&name),
        Some((Phase::Pending, Some(Reason::NameClash)))
    );
    let secret = w
        .cluster
        .body(ObjectKind::Secret, "micold-d1-config")
        .unwrap();
    assert!(secret["metadata"]["labels"]["micold.dev/instance"].is_null());
    assert!(!w.has(ObjectKind::Deployment, "micold-d1"));
}

/// A store whose list always fails: the pass errors, the leader keeps renewing.
struct BrokenStore;

impl InstanceStore for BrokenStore {
    fn instances(&self) -> BoxFuture<'_, Result<Vec<InstanceObject>, String>> {
        Box::pin(async { Err("api down".to_owned()) })
    }
    fn templates(&self) -> BoxFuture<'_, Result<Vec<TemplateObject>, String>> {
        Box::pin(async { Err("api down".to_owned()) })
    }
    fn worker_settings<'a>(
        &'a self,
        _: &'a str,
    ) -> BoxFuture<'a, Result<Option<WorkerSettingsSpec>, String>> {
        Box::pin(async { Err("the API server is away".to_owned()) })
    }
    fn set_status<'a>(
        &'a self,
        _: &'a str,
        _: &'a DaemonInstanceStatus,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
    fn set_finalizer<'a>(&'a self, _: &'a str, _: bool) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

#[tokio::test]
async fn a_failed_pass_keeps_the_lead_and_retries_after_a_renew() {
    let w = world(Retention::Delete);
    let mut exec = executor(&w.store, &w.cluster, &w.tokens);
    exec.store = Arc::new(BrokenStore);
    let lease = Arc::new(MemoryLease::default());
    let listener = Listener {
        exec,
        lease: lease.clone(),
        identity: "a".into(),
        wake: Arc::new(tokio::sync::Notify::new()),
    };
    assert_eq!(
        listener.step(100, true).await,
        Some(Some(micold_orchestrator::fleet::listener::run::RENEW))
    );
    assert_eq!(lease.holder().as_deref(), Some("a"));
}

#[tokio::test(start_paused = true)]
async fn run_reconciles_at_once_and_again_on_a_watch_wake_up() {
    let w = world(Retention::Delete);
    let lease = Arc::new(MemoryLease::default());
    let listener = replica(&w, &lease, "a");
    let wake = listener.wake.clone();
    let task = tokio::spawn(async move { listener.run().await });
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    assert_eq!(lease.holder().as_deref(), Some("a"), "leads at once");
    let calls = w.cluster.calls().len();
    w.store.create(coordinator("d1"));
    wake.notify_one();
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    assert!(
        w.store.get("micold-d1").unwrap().has_finalizer,
        "a wake-up runs a pass without waiting for the resync"
    );
    for _ in 0..4 {
        tokio::time::sleep(micold_orchestrator::fleet::listener::run::RENEW).await;
    }
    assert!(w.cluster.calls().len() > calls, "requeued passes follow");
    task.abort();
}

/// The Deployment `name`'s pod template.
fn pod_template(w: &World, name: &str) -> serde_json::Value {
    w.cluster.body(ObjectKind::Deployment, name).unwrap()["spec"]["template"].clone()
}

fn status_of(w: &World, name: &str) -> DaemonInstanceStatus {
    w.store.get(name).unwrap().status.unwrap()
}

#[tokio::test]
async fn a_template_edit_replaces_the_pod_on_the_same_claim() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    let before = pod_template(&w, "micold-d1");
    let old_pods = w.pods_of("micold-d1");
    let old_hash = status_of(&w, &name).template_hash.unwrap();
    assert_eq!(
        before["metadata"]["annotations"]["micold.dev/template-hash"],
        old_hash.as_str()
    );
    // Enrolled by now: the new pod template has no enrol init container.
    *w.tokens.enrolled.lock().unwrap() = true;
    let mut t = template(Retention::Delete);
    t.image = "micold-daemon:next".into();
    t.roles.coordinator.cpu.requests = "500m".into();
    t.roles.coordinator.cpu.limits = None;
    w.store.put_template("default", 2, t);
    w.passes(1).await;
    assert_eq!(w.count("patch deployments micold-d1"), 1);
    assert_eq!(w.phase(&name), Some((Phase::Updating, None)));
    w.passes(2).await;
    let after = pod_template(&w, "micold-d1");
    let daemon = &after["spec"]["containers"][0];
    assert_eq!(daemon["image"], "micold-daemon:next");
    assert_eq!(daemon["resources"]["requests"]["cpu"], "500m");
    let inits = |pod: &Value| -> Vec<String> {
        let inits = pod["spec"]["initContainers"].as_array().unwrap();
        inits
            .iter()
            .map(|c| c["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(inits(&before), ["seed", "enroll"]);
    assert_eq!(
        inits(&after),
        ["seed", "identity"],
        "the patch replaces the init containers whole: {after}"
    );
    let now = w.pods_of("micold-d1");
    assert_eq!(now.len(), 1);
    assert_ne!(now, old_pods, "Kubernetes replaced the pod");
    let status = status_of(&w, &name);
    assert_eq!((status.phase, status.reason), (Phase::Ready, None));
    assert_eq!(status.template_generation, Some(2));
    assert_ne!(status.template_hash, Some(old_hash));
    assert_eq!(
        after["metadata"]["annotations"]["micold.dev/template-hash"],
        status.template_hash.unwrap().as_str()
    );
    assert_eq!(w.count("patch deployments"), 1, "rolled once");
    assert_eq!(w.count("create persistentvolumeclaims"), 1);
    assert_eq!(w.count("create deployments"), 1);
}

#[tokio::test]
async fn a_listener_restart_or_an_edit_outside_the_inputs_rolls_nothing_out() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    let pods = w.pods_of("micold-d1");
    let restarted = executor(&w.store, &w.cluster, &w.tokens);
    restarted.reconcile_all().await.unwrap();
    let mut t = template(Retention::Delete);
    t.max_instances = 3;
    w.store.put_template("default", 2, t);
    w.passes(2).await;
    assert_eq!(w.count("patch "), 0, "{:?}", w.cluster.calls());
    assert_eq!(w.pods_of("micold-d1"), pods);
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    assert_eq!(status_of(&w, &name).template_generation, Some(2));
}

/// #3110 FR-007: the objects as a release from before the memory request made them, by their hashes,
/// under a listener of this one: no action, also for a worker that waits for room.
#[tokio::test]
async fn a_listener_upgrade_over_unchanged_values_makes_no_action() {
    let w = world(Retention::Delete);
    w.store.put_settings(VALUES, memory("8Gi"));
    let coordinator = w.store.create(coordinator("d1"));
    let (worker, _) = w.runs("w1").await;
    let marks = |name: &str| {
        let annotations = &pod_template(&w, name)["metadata"]["annotations"];
        [
            "template-hash",
            "worker-settings-hash",
            "worker-settings-source",
        ]
        .map(|mark| {
            annotations[format!("micold.dev/{mark}")]
                .as_str()
                .map(str::to_owned)
        })
    };
    let made = |hash: &str| Some(hash.to_owned());
    assert_eq!(marks(&coordinator), [made("1f4a9f3c8446a169"), None, None]);
    assert_eq!(
        marks(&worker),
        [
            made("2dd9bc013ff33adf"),
            made("2b8361bf308cc463"),
            made("33da485dc7481f03")
        ]
    );
    let before = w.writes();
    let upgraded = executor(&w.store, &w.cluster, &w.tokens);
    for _ in 0..3 {
        upgraded.reconcile_all().await.unwrap();
    }
    assert_eq!(w.writes(), before);
    let applied = status_of(&w, &worker).applied.unwrap();
    assert_eq!(
        serde_json::to_value(applied).unwrap(),
        json!({"settingsHash": "2b8361bf308cc463", "memory": (8 * GIB).to_string(), "cpu": "100m"}),
        "the status is as it was"
    );
}

#[tokio::test]
async fn rollout_concurrency_one_rolls_one_instance_at_a_time() {
    let w = world(Retention::Delete);
    let names = [
        w.store.create(coordinator("d1")),
        w.store.create(coordinator("d2")),
    ];
    w.passes(2).await;
    // New pods stay not ready until the test lets them run.
    w.cluster.set_pod_status(json!({"phase": "Pending"}));
    let mut t = template(Retention::Delete);
    t.image = "micold-daemon:next".into();
    w.store.put_template("default", 2, t);
    let in_flight = |w: &World| {
        names
            .iter()
            .filter(|n| {
                matches!(
                    w.phase(n),
                    Some((Phase::Updating, None)) | Some((Phase::Starting, _))
                )
            })
            .count()
    };
    for _ in 0..3 {
        w.passes(1).await;
        assert_eq!(in_flight(&w), 1, "{:?}", names.map(|n| w.phase(&n)));
    }
    assert_eq!(w.count("patch deployments"), 1);
    assert_eq!(
        w.phase(&names[1]),
        Some((Phase::Updating, Some(Reason::RolloutPending)))
    );
    // The first one's new pod runs: the second follows.
    w.cluster.set_pod_status(json!({"phase": "Running"}));
    let first = w.pods_of("micold-d1");
    w.cluster
        .delete(ObjectKind::Pod, &first[0], None)
        .await
        .unwrap();
    w.passes(1).await;
    assert_eq!(w.phase(&names[0]), Some((Phase::Ready, None)));
    assert_eq!(w.count("patch deployments micold-d2"), 1);
    w.passes(2).await;
    for n in &names {
        assert_eq!(w.phase(n), Some((Phase::Ready, None)));
    }
}

#[tokio::test]
async fn a_failed_rollout_holds_the_queue() {
    let w = world(Retention::Delete);
    let names = [
        w.store.create(coordinator("d1")),
        w.store.create(coordinator("d2")),
    ];
    w.passes(2).await;
    w.cluster
        .set_pod_status(json!({"phase": "Pending", "containerStatuses": [
        {"name": "daemon", "state": {"waiting": {"reason": "ImagePullBackOff"}}}]}));
    let mut t = template(Retention::Delete);
    t.image = "micold-daemon:missing".into();
    w.store.put_template("default", 2, t);
    w.passes(4).await;
    assert_eq!(
        w.phase(&names[0]),
        Some((Phase::Updating, Some(Reason::ImagePull)))
    );
    assert_eq!(
        w.phase(&names[1]),
        Some((Phase::Updating, Some(Reason::RolloutPending)))
    );
    assert_eq!(w.count("patch deployments"), 1, "{:?}", w.cluster.calls());
}

#[tokio::test]
async fn a_storage_change_is_reported_and_not_rolled_out() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    let pods = w.pods_of("micold-d1");
    let mut t = template(Retention::Delete);
    t.storage.size = "2Gi".into();
    w.store.put_template("default", 2, t);
    w.passes(2).await;
    assert_eq!(w.count("patch "), 0, "{:?}", w.cluster.calls());
    assert_eq!(w.pods_of("micold-d1"), pods);
    let status = status_of(&w, &name);
    assert_eq!(
        (status.phase, status.reason),
        (Phase::Ready, Some(Reason::StorageDrift))
    );
    assert!(status.message.unwrap().contains("2Gi"));
    let claim = w.cluster.body(ObjectKind::Pvc, "micold-d1-data").unwrap();
    assert_eq!(claim["spec"]["resources"]["requests"]["storage"], "1Gi");
    // The template back at the claim's size: nothing to report.
    w.store
        .put_template("default", 3, template(Retention::Delete));
    w.passes(2).await;
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    assert_eq!(w.pods_of("micold-d1"), pods);
}

// ---- #2996 M2: the project's values, the gate and the worker's strategy ----

/// The values object of the project whose workers these are.
const VALUES: &str = "project-1";

fn worker(id: &str) -> DaemonInstanceSpec {
    DaemonInstanceSpec {
        role: Role::Worker,
        parent: Some(ParentRef {
            name: "coordinator-c1".into(),
        }),
        worker_settings_ref: Some(WorkerSettingsRef {
            name: VALUES.into(),
        }),
        ..coordinator(id)
    }
}

fn values(settings: Value) -> Result<WorkerSettingsSpec, String> {
    let mut spec = settings;
    spec["project"] = json!("p");
    Ok(serde_json::from_value(spec).unwrap())
}

fn unreadable() -> Result<WorkerSettingsSpec, String> {
    Err("etcdserver: request timed out".to_owned())
}

fn memory(quantity: &str) -> Result<WorkerSettingsSpec, String> {
    values(json!({"memory": {"value": quantity}}))
}

const GIB: u64 = 1 << 30;

impl World {
    /// What the pod of the worker `name` was made with, as its daemon reads it.
    fn worker_file(&self, name: &str) -> WorkerFile {
        let secret = self
            .cluster
            .body(ObjectKind::Secret, &format!("{name}-config"));
        let text = &secret.unwrap()["stringData"]["worker.toml"];
        WorkerFile::parse(text.as_str().unwrap()).unwrap()
    }

    /// The one pod of `deployment` that is not being deleted, with its body.
    async fn live(&self, deployment: &str) -> (String, Value) {
        let selector = format!("micold.dev/instance={deployment}");
        let pods = self.cluster.list(ObjectKind::Pod, &selector).await.unwrap();
        let live: Vec<_> = pods.iter().filter(|p| !p.deleting).collect();
        assert_eq!(live.len(), 1, "{live:?}");
        let name = live[0].name.clone();
        let body = self.cluster.body(ObjectKind::Pod, &name).unwrap();
        (name, body)
    }

    /// The running worker `id`, made with the values there are.
    async fn runs(&self, id: &str) -> (String, String) {
        let name = self.store.create(worker(id));
        self.passes(3).await;
        assert_eq!(self.phase(&name), Some((Phase::Ready, None)));
        let pod = self.live(&name).await.0;
        (name, pod)
    }

    async fn kill(&self, pod: &str) {
        let killed = self.cluster.delete(ObjectKind::Pod, pod, None).await;
        killed.unwrap();
    }

    /// `micold-daemon:next` in the template, a change that every pod is made again for.
    fn edit_template(&self, generation: i64) {
        let mut t = template(Retention::Delete);
        t.image = "micold-daemon:next".into();
        self.store.put_template("default", generation, t);
    }
}

fn gated(pod: &Value) -> bool {
    !pod["spec"]["nodeName"].is_string()
        && pod["spec"]["schedulingGates"][0]["name"] == "micold.dev/worker-settings"
}

fn memory_of(pod: &Value) -> u64 {
    let limit = &pod["spec"]["containers"][0]["resources"]["limits"]["memory"];
    limit.as_str().unwrap().parse().unwrap()
}

fn sizes(applied: Option<&AppliedSettings>) -> Option<(u64, &str)> {
    applied.map(|a| (a.memory.parse().unwrap(), a.cpu.as_str()))
}

#[tokio::test]
async fn a_worker_waits_at_its_gate_and_starts_with_the_values_in_force() {
    let w = world(Retention::Delete);
    w.store.put_settings(VALUES, memory("8Gi"));
    let name = w.store.create(worker("w1"));
    w.passes(1).await;
    let (pod, body) = w.live(&name).await;
    assert!(gated(&body), "{body}");
    let strategy = &w.cluster.body(ObjectKind::Deployment, &name).unwrap()["spec"]["strategy"];
    assert_eq!(strategy["type"], "RollingUpdate");
    assert_eq!(strategy["rollingUpdate"]["maxSurge"], 0);
    w.passes(1).await;
    assert_eq!(w.phase(&name), Some((Phase::Starting, None)));
    let status = status_of(&w, &name);
    assert_eq!(sizes(status.wanted.as_ref()), Some((8 * GIB, "100m")));
    assert_eq!(status.applied, None);
    w.passes(1).await;
    let (same, body) = w.live(&name).await;
    assert_eq!(same, pod, "the pod itself goes on");
    assert!(!gated(&body), "{body}");
    assert_eq!(memory_of(&body), 8 * GIB);
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    let status = status_of(&w, &name);
    assert_eq!(sizes(status.applied.as_ref()), Some((8 * GIB, "100m")));
    assert_eq!(status.wanted, None);
    assert_eq!(w.count("patch pods"), 1);
    assert_eq!(w.count("patch deployments"), 0);
    assert!(w.worker_file(&name).hold_resume);
}

/// T083, FR-021, FR-022, FR-027: the script and the variables go into the Secret of a pod that is
/// made or replaced; a running one, whose container can start again, keeps its own.
#[tokio::test]
async fn a_script_and_variables_reach_the_daemon_with_the_next_pod() {
    let w = world(Retention::Delete);
    let with = |script: &str| {
        values(json!({
            "startupScript": {"value": script},
            "env": [{"name": "CACHE", "value": "/c"}, {"name": "PATH", "value": "/x"}]
        }))
    };
    w.store.put_settings(VALUES, with("first\n"));
    let (name, pod) = w.runs("w1").await;
    let first = w.worker_file(&name);
    assert_eq!(first.startup_script.as_deref(), Some("first\n"));
    let given: Vec<_> = first
        .env
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_str()))
        .collect();
    assert_eq!(
        given,
        [("CACHE", "/c")],
        "one that the product sets is left out"
    );
    let hash = source_hash(with("first\n").ok().as_ref());
    assert_eq!(first.settings_source, Some(hash));

    let before = w.writes();
    w.store.put_settings(VALUES, with("second\n"));
    w.passes(3).await;
    assert_eq!(w.writes(), before, "nothing is written to the cluster");
    assert_eq!(w.worker_file(&name), first);
    w.kill(&pod).await;
    w.passes(3).await;
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    let second = w.worker_file(&name);
    assert_eq!(second.startup_script.as_deref(), Some("second\n"));
    assert_ne!(second.settings_source, first.settings_source);
}

/// T092, FR-023, FR-024: so do the additions; one of the cluster that would widen the permissions is
/// left out, and one that was reverted is missing in the next pod.
#[tokio::test]
async fn the_additions_reach_the_daemon_with_the_next_pod() {
    let w = world(Retention::Delete);
    let one = |content: &str| json!([{"name": "a", "content": content}]);
    let hook = r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "x"}]}]}}"#;
    let all = values(json!({
        "instructions": {"value": "be short"},
        "skills": [{"name": "a", "content": "Run them."},
                   {"name": "b", "content": "---\nallowed-tools: Bash\n---\n"}],
        "hooks": one(hook),
        "mcpServers": one(r#"{"command": "db"}"#)
    }));
    w.store.put_settings(VALUES, all);
    let (name, pod) = w.runs("w1").await;
    let given = w.worker_file(&name).additions;
    let settings: Vec<String> = given.settings().collect();
    assert_eq!(
        settings,
        ["instructions", "skill:a", "hook:a", "mcp_server:a"]
    );
    assert_eq!(given.instructions.as_deref(), Some("be short"));
    assert_eq!(
        (given.skills["a"].as_str(), given.hooks["a"].as_str()),
        ("Run them.", hook)
    );
    w.store
        .put_settings(VALUES, values(json!({"skills": one("Run them.")})));
    w.passes(3).await;
    assert_eq!(w.worker_file(&name).additions, given, "it runs");
    w.kill(&pod).await;
    w.passes(3).await;
    let next: Vec<String> = w.worker_file(&name).additions.settings().collect();
    assert_eq!(next, ["skill:a"]);
}

/// The gate of another controller is not the listener's to open.
#[tokio::test]
async fn only_the_listeners_own_gate_is_opened() {
    let w = world(Retention::Delete);
    let name = w.store.create(worker("w1"));
    w.passes(1).await;
    let (pod, _) = w.live(&name).await;
    let both = json!({"spec": {"schedulingGates":
        [{"name": "example.com/queue"}, {"name": "micold.dev/worker-settings"}]}});
    let patched = w.cluster.patch(ObjectKind::Pod, &pod, &both).await;
    patched.unwrap();
    w.passes(3).await;
    let (_, body) = w.live(&name).await;
    assert_eq!(
        body["spec"]["schedulingGates"],
        json!([{"name": "example.com/queue"}])
    );
    assert_eq!(w.phase(&name), Some((Phase::Starting, None)));
}

/// FR-028: the values change under a running worker, and nothing happens until its pod goes.
#[tokio::test]
async fn a_change_of_the_values_waits_for_the_next_pod() {
    let w = world(Retention::Delete);
    let (name, pod) = w.runs("w1").await;
    let before = w.writes();
    let ready = status_of(&w, &name);
    w.store.put_settings(VALUES, memory("8Gi"));
    w.passes(3).await;
    assert_eq!(w.writes(), before, "nothing is written to the cluster");
    assert_eq!(status_of(&w, &name), ready);
    assert_eq!(w.live(&name).await.0, pod);

    w.kill(&pod).await;
    let (old, body) = w.live(&name).await;
    assert!(gated(&body) && memory_of(&body) == 128 << 20, "{body}");
    w.passes(1).await;
    let status = status_of(&w, &name);
    assert_eq!((status.phase, status.reason), (Phase::Starting, None));
    assert_eq!(sizes(status.applied.as_ref()), Some((128 << 20, "100m")));
    assert_eq!(sizes(status.wanted.as_ref()), Some((8 * GIB, "100m")));
    let (new, body) = w.live(&name).await;
    assert!(new != old && gated(&body), "{body}");
    w.passes(2).await;
    let (now, body) = w.live(&name).await;
    assert_eq!((now, memory_of(&body)), (new, 8 * GIB));
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    assert_eq!(w.count("patch deployments"), 1);
    assert_eq!(w.count("create persistentvolumeclaims"), 1);
}

/// #3110 FR-001, FR-003, FR-008: the template's two numbers are in the worker's pod; a project's
/// request reaches the next one and leaves the running one alone.
#[tokio::test]
async fn both_memory_values_reach_the_next_pod() {
    let w = world(Retention::Delete);
    let mut t = template(Retention::Delete);
    t.roles.worker.memory.limits = Some("6Gi".into());
    w.store.put_template("default", 2, t);
    let (name, pod) = w.runs("w1").await;
    let memory = |body: &Value| {
        let resources = &body["spec"]["containers"][0]["resources"];
        ["requests", "limits"].map(|what| {
            let bytes: u64 = resources[what]["memory"].as_str().unwrap().parse().unwrap();
            bytes >> 20
        })
    };
    assert_eq!(memory(&w.live(&name).await.1), [128, 6144]);
    let said = |applied: Option<AppliedSettings>| {
        let applied = applied.unwrap();
        (applied.memory, applied.memory_request)
    };
    let mib = |n: u64| (n << 20).to_string();
    let applied = status_of(&w, &name).applied;
    assert_eq!(said(applied), (mib(6144), Some(mib(128))));

    let request = json!({"memoryRequest": {"value": "2Gi"}});
    w.store.put_settings(VALUES, values(request));
    w.passes(3).await;
    assert_eq!(w.live(&name).await.0, pod, "the running one stays");
    w.kill(&pod).await;
    w.passes(3).await;
    assert_eq!(memory(&w.live(&name).await.1), [2048, 6144]);
    let applied = status_of(&w, &name).applied;
    assert_eq!(said(applied), (mib(6144), Some(mib(2048))));
}

/// T055, FR-027, US4.1: a confirmed processor value is what the next pod asks for and may use, and
/// the running one keeps its own.
#[tokio::test]
async fn a_confirmed_cpu_value_reaches_the_next_pod() {
    let w = world(Retention::Delete);
    let (name, pod) = w.runs("w1").await;
    let cpu = |body: &Value| {
        let resources = &body["spec"]["containers"][0]["resources"];
        let of = |what: &str| resources[what]["cpu"].as_str().unwrap().to_owned();
        (of("requests"), of("limits"))
    };
    let same = |cpu: &str| (cpu.to_owned(), cpu.to_owned());
    w.store
        .put_settings(VALUES, values(json!({"cpu": {"value": "2"}})));
    w.passes(3).await;
    let (now, body) = w.live(&name).await;
    assert_eq!((now, cpu(&body)), (pod.clone(), same("100m")));
    w.kill(&pod).await;
    w.passes(3).await;
    let (_, body) = w.live(&name).await;
    assert!(body["spec"]["nodeName"].is_string(), "{body}");
    assert_eq!(cpu(&body), same("2000m"));
    assert_eq!(memory_of(&body), 128 << 20, "the template's");
}

/// #2968 FR-001, SC-003: a suspended worker counts for as long as its pod has not ended, and no
/// longer. It comes back within the limit, on its claim.
#[tokio::test]
async fn a_suspended_worker_counts_until_its_pod_is_gone() {
    let w = world(Retention::Delete);
    let (name, pod) = w.runs("w1").await;
    w.runs("w2").await;
    assert_eq!(status_of(&w, &name).pod_left, Some(true), "it runs");
    let full = Some((Phase::Pending, Some(Reason::TemplateFull)));
    let third = w.store.create(worker("w3"));
    w.cluster.pods_linger(1_700_000_100);
    w.store.suspend(&name, true);
    w.passes(3).await;
    let status = status_of(&w, &name);
    assert_eq!(
        (status.phase, status.pod_left),
        (Phase::Suspended, Some(true))
    );
    assert!(status.counts());
    assert_eq!(w.phase(&third), full, "its pod terminates");
    let wait = w.exec.reconcile_all().await.unwrap();
    assert_eq!(wait, std::time::Duration::from_secs(2), "looked at again");

    w.cluster.set_status_of(&pod, json!({"phase": "Succeeded"}));
    w.passes(4).await;
    let status = status_of(&w, &name);
    assert_eq!(
        (status.phase, status.pod_left),
        (Phase::Suspended, Some(false))
    );
    assert!(!status.counts());
    assert_eq!(w.phase(&third), Some((Phase::Ready, None)));

    // Back: not above the limit, and then on what it had.
    w.store.suspend(&name, false);
    w.passes(3).await;
    assert_eq!(w.phase(&name), full);
    let replicas = |w: &World| {
        let body = w.cluster.body(ObjectKind::Deployment, &name).unwrap();
        body["spec"]["replicas"].clone()
    };
    assert_eq!(replicas(&w), 0);
    assert!(w.has(ObjectKind::Pvc, "micold-w1-data"));
    w.store.suspend(&third, true);
    let third_pod = w.live(&third).await.0;
    w.passes(2).await;
    w.cluster
        .set_status_of(&third_pod, json!({"phase": "Succeeded"}));
    w.passes(4).await;
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    assert_eq!(replicas(&w), 1);
    assert_eq!(w.count("create persistentvolumeclaims"), 3);
}

/// #2968 FR-009, plan *Design* 8: what was confirmed while a worker had no pod holds for the pod that it
/// comes back in.
#[tokio::test]
async fn a_worker_comes_back_with_the_size_in_force() {
    let w = world(Retention::Delete);
    let (name, pod) = w.runs("w1").await;
    assert_eq!(memory_of(&w.live(&name).await.1), 128 << 20);
    w.store.suspend(&name, true);
    w.passes(2).await;
    w.cluster.set_status_of(&pod, json!({"phase": "Succeeded"}));
    w.passes(2).await;
    assert_eq!(status_of(&w, &name).pod_left, Some(false));
    w.store.put_settings(VALUES, memory("8Gi"));
    w.passes(2).await;
    w.store.suspend(&name, false);
    w.passes(6).await;
    let (back, body) = w.live(&name).await;
    assert_ne!(back, pod);
    assert_eq!(memory_of(&body), 8 * GIB);
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    assert_eq!(w.count("create persistentvolumeclaims"), 1);
}

/// #2968: what holds for a worker says nothing of a coordinator: suspended, it keeps its place.
#[tokio::test]
async fn a_suspended_coordinator_counts_as_before() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    w.runs("w1").await;
    w.store.suspend(&name, true);
    w.passes(3).await;
    let status = status_of(&w, &name);
    assert_eq!((status.phase, status.pod_left), (Phase::Suspended, None));
    assert!(status.counts());
    let next = w.store.create(worker("w2"));
    w.passes(3).await;
    assert_eq!(
        w.phase(&next),
        Some((Phase::Pending, Some(Reason::TemplateFull)))
    );
}

/// #2915 FR-024, #2968: the volume of a worker that waits for a place to come back in is gone: that is
/// told, and no empty one is made.
#[tokio::test]
async fn a_volume_lost_while_its_worker_waits_for_a_place_is_told() {
    let w = world(Retention::Delete);
    let (name, _) = w.runs("w1").await;
    w.runs("w2").await;
    w.store.suspend(&name, true);
    w.passes(3).await;
    w.runs("w3").await;
    w.store.suspend(&name, false);
    w.passes(2).await;
    assert_eq!(
        w.phase(&name),
        Some((Phase::Pending, Some(Reason::TemplateFull)))
    );
    let claim = w.cluster.delete(ObjectKind::Pvc, "micold-w1-data", None);
    claim.await.unwrap();
    w.passes(2).await;
    assert_eq!(
        w.phase(&name),
        Some((Phase::Failed, Some(Reason::IdentityMissing)))
    );
    assert!(!w.has(ObjectKind::Pvc, "micold-w1-data"));
}

/// A suspended worker's new pod is made once, from the values of then.
#[tokio::test]
async fn a_resumed_worker_has_the_values_of_then() {
    let w = world(Retention::Delete);
    let (name, _) = w.runs("w1").await;
    w.store.suspend(&name, true);
    w.passes(2).await;
    let status = status_of(&w, &name);
    assert_eq!((status.phase, status.wanted), (Phase::Suspended, None));
    w.store.put_settings(VALUES, memory("8Gi"));
    w.store.suspend(&name, false);
    w.passes(1).await;
    let (pod, body) = w.live(&name).await;
    assert_eq!(memory_of(&body), 8 * GIB);
    w.passes(2).await;
    assert_eq!(w.live(&name).await.0, pod, "made once");
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
}

#[tokio::test]
async fn values_that_cannot_be_read_hold_the_pod_until_they_can() {
    let w = world(Retention::Delete);
    // No pod is made.
    w.store.put_settings(VALUES, unreadable());
    let name = w.store.create(worker("w1"));
    let wait = w.exec.reconcile_all().await.unwrap();
    assert!(wait <= std::time::Duration::from_secs(5), "{wait:?}");
    assert!(!w.has(ObjectKind::Deployment, &name));
    let unread = Some(Reason::Internal);
    assert_eq!(w.phase(&name), Some((Phase::Pending, unread)));
    // A coordinator has nothing to do with them.
    let other = w.store.create(coordinator("d1"));
    w.passes(2).await;
    assert_eq!(w.phase(&other), Some((Phase::Ready, None)));
    // Not there is no error: the worker is made without a value.
    w.store.put_settings(VALUES, values(json!({})));
    w.passes(1).await;
    let (pod, _) = w.live(&name).await;
    // No gate is opened.
    w.store.put_settings(VALUES, unreadable());
    w.passes(3).await;
    assert!(gated(&w.live(&name).await.1));
    assert_eq!(w.count("patch "), 0, "{:?}", w.cluster.calls());
    w.store.put_settings(VALUES, values(json!({})));
    w.passes(2).await;
    assert_eq!(w.live(&name).await.0, pod);
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    // None is made for a resumed worker, which says why.
    w.store.suspend(&name, true);
    w.passes(2).await;
    w.store.put_settings(VALUES, unreadable());
    w.store.suspend(&name, false);
    w.passes(2).await;
    assert_eq!(w.phase(&name), Some((Phase::Starting, unread)));
    assert_eq!(w.pods_of(&name), Vec::<String>::new());
    w.store.put_settings(VALUES, values(json!({})));
    w.passes(3).await;
    let (pod, _) = w.live(&name).await;
    // No pod template is replaced.
    let ready = status_of(&w, &name);
    w.store.put_settings(VALUES, unreadable());
    w.store.suspend(&other, true);
    w.passes(2).await;
    w.edit_template(2);
    let before = w.writes();
    w.passes(3).await;
    assert_eq!(w.writes(), before);
    assert_eq!(status_of(&w, &name), ready);
    w.store.put_settings(VALUES, values(json!({})));
    w.passes(3).await;
    assert_ne!(w.live(&name).await.0, pod);
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
}

/// A pod that is not on a node needs no turn, whatever the others do: one rollout has failed and
/// holds the queue, and the worker whose pod goes comes back with the new template all the same.
#[tokio::test]
async fn a_worker_without_a_placed_pod_does_not_wait_for_a_rollout() {
    let w = world(Retention::Delete);
    let (first, _) = w.runs("w1").await;
    let (second, pod) = w.runs("w2").await;
    let no_image = json!({"phase": "Pending", "containerStatuses": [
        {"name": "daemon", "state": {"waiting": {"reason": "ImagePullBackOff"}}}]});
    w.cluster.set_pod_status(no_image);
    w.edit_template(2);
    w.passes(3).await;
    let failed = Some((Phase::Updating, Some(Reason::ImagePull)));
    assert_eq!(w.phase(&first), failed);
    let waits = Some((Phase::Updating, Some(Reason::RolloutPending)));
    assert_eq!(w.phase(&second), waits);
    assert_eq!(w.live(&second).await.0, pod, "it still runs");

    w.cluster.set_pod_status(json!({"phase": "Running"}));
    w.store.put_settings(VALUES, memory("8Gi"));
    w.kill(&pod).await;
    w.passes(1).await;
    assert_eq!(w.phase(&second), Some((Phase::Updating, None)));
    w.passes(2).await;
    assert_eq!(w.phase(&second), Some((Phase::Ready, None)));
    let (_, body) = w.live(&second).await;
    let image = &body["spec"]["containers"][0]["image"];
    assert_eq!(
        (image, memory_of(&body)),
        (&json!("micold-daemon:next"), 8 * GIB)
    );
    assert_eq!(w.phase(&first), failed);
}

/// Research R2: two pods never share the volume. The node of the old pod is lost, so it stays
/// `Terminating`: the new one is there at once and waits, until 10 seconds after the time the old
/// one had to be gone by.
#[tokio::test]
async fn the_gate_stays_shut_while_another_pod_may_run() {
    let w = world(Retention::Delete);
    let (name, pod) = w.runs("w1").await;
    w.store.put_settings(VALUES, memory("8Gi"));
    let clock = 1_700_000_000;
    w.cluster.pods_linger(clock - 10);
    w.kill(&pod).await;
    w.passes(4).await;
    let (new, body) = w.live(&name).await;
    assert_ne!(new, pod);
    assert!(gated(&body) && memory_of(&body) == 8 * GIB, "{body}");
    let status = status_of(&w, &name);
    assert_eq!(
        status.pod_name.as_ref(),
        Some(&new),
        "the newest that stays"
    );
    assert_eq!((status.phase, status.reason), (Phase::Starting, None));
    let wait = w.exec.reconcile_all().await.unwrap();
    assert_eq!(wait, std::time::Duration::from_secs(2), "looked at again");
    let later = Executor {
        wall_secs: || 1_700_000_001,
        ..executor(&w.store, &w.cluster, &w.tokens)
    };
    later.reconcile_all().await.unwrap();
    assert!(!gated(&w.live(&name).await.1));
    assert!(w.has(ObjectKind::Pod, &pod), "it is left where it is");
}

/// An evicted pod keeps its node's name and stays listed, but nothing runs there: a value that is
/// made smaller to fit the quota reaches the replacement that the quota refuses.
#[tokio::test]
async fn an_ended_pod_is_not_placed() {
    let w = world(Retention::Delete);
    w.store.put_settings(VALUES, memory("8Gi"));
    let (name, pod) = w.runs("w1").await;
    let refusal = "pods \"x\" is forbidden: exceeded quota: sessions";
    w.cluster.refuse_pods(Some(refusal));
    w.cluster
        .set_status_of(&pod, json!({"phase": "Failed", "reason": "Evicted"}));
    w.store.put_settings(VALUES, memory("4Gi"));
    w.passes(1).await;
    assert_eq!(w.count("patch deployments"), 1, "at once");
    assert_eq!(memory_of(&pod_template(&w, &name)), 4 * GIB);
    let status = status_of(&w, &name);
    assert_eq!(sizes(status.wanted.as_ref()), Some((4 * GIB, "100m")));
    assert_eq!(sizes(status.applied.as_ref()), Some((8 * GIB, "100m")));
    w.passes(2).await;
    let status = status_of(&w, &name);
    let no_room = (Phase::Starting, Some(Reason::QuotaExceeded));
    assert_eq!((status.phase, status.reason), no_room);
    assert_eq!(status.message.as_deref(), Some(refusal));
    assert_eq!(sizes(status.wanted.as_ref()), Some((4 * GIB, "100m")));
    assert_eq!(w.count("patch deployments"), 1, "once");

    w.cluster.refuse_pods(None);
    w.passes(3).await;
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    let new = status_of(&w, &name).pod_name.unwrap();
    assert_ne!(new, pod);
    let body = w.cluster.body(ObjectKind::Pod, &new).unwrap();
    assert_eq!(memory_of(&body), 4 * GIB);
}

/// Another pod that has ended holds nothing; one that still runs does, also without a deletion.
#[tokio::test]
async fn an_ended_pod_does_not_hold_the_gate() {
    let w = world(Retention::Delete);
    let name = w.store.create(worker("w1"));
    w.passes(1).await;
    let ours = [("micold.dev/instance", "micold-w1")];
    // Seeded after it, so it has to be older than the gated one to be no more than another pod.
    w.cluster
        .seed_older(ObjectKind::Pod, "micold-w1-evicted", &ours);
    w.cluster
        .set_status_of("micold-w1-evicted", json!({"phase": "Running"}));
    w.passes(3).await;
    let shut = |w: &World| {
        let pods = w.pods_of("micold-w1");
        gated(&w.cluster.body(ObjectKind::Pod, &pods[0]).unwrap())
    };
    assert!(shut(&w));
    for ended in ["Failed", "Succeeded"] {
        w.cluster
            .set_status_of("micold-w1-evicted", json!({"phase": ended}));
    }
    w.passes(2).await;
    assert!(!shut(&w));
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
}

/// A worker from before #2996: `Recreate`, no gate, no mark of any values. The first rollout, in
/// its turn, gives it all three.
#[tokio::test]
async fn a_worker_from_before_gets_the_gate_with_its_rollout() {
    let w = world(Retention::Delete);
    let (name, _) = w.runs("w1").await;
    let old = json!({
        "spec": {
            "strategy": {"type": "Recreate", "rollingUpdate": null},
            "template": {
                "metadata": {"annotations": {
                    "micold.dev/template-hash": "before",
                    "micold.dev/worker-settings-hash": null,
                    "micold.dev/worker-settings-source": null
                }},
                "spec": {"schedulingGates": null}
            }
        }
    });
    let made = w.cluster.patch(ObjectKind::Deployment, &name, &old).await;
    made.unwrap();
    let (pod, body) = w.live(&name).await;
    assert!(!gated(&body), "{body}");
    w.store.put_settings(VALUES, memory("8Gi"));
    w.passes(1).await;
    assert_eq!(w.phase(&name), Some((Phase::Updating, None)));
    w.passes(3).await;
    let (new, body) = w.live(&name).await;
    assert_ne!(new, pod);
    assert_eq!(memory_of(&body), 8 * GIB);
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    let deployment = w.cluster.body(ObjectKind::Deployment, &name).unwrap();
    assert_eq!(deployment["spec"]["strategy"]["type"], "RollingUpdate");
}

/// No token while the pod is not placed: the worker says why, and holds nobody's turn.
#[tokio::test]
async fn a_failed_replacement_of_a_waiting_pod_is_told_as_a_start() {
    let w = world(Retention::Delete);
    let (name, pod) = w.runs("w1").await;
    w.store.put_settings(VALUES, memory("8Gi"));
    *w.tokens.down.lock().unwrap() = true;
    w.kill(&pod).await;
    w.passes(1).await;
    let why = Some(Reason::EnrollmentTokenUnavailable);
    assert_eq!(w.phase(&name), Some((Phase::Starting, why)));
    let had = status_of(&w, &name).applied;
    assert_eq!(sizes(had.as_ref()), Some((128 << 20, "100m")), "kept");
    *w.tokens.down.lock().unwrap() = false;
    w.passes(3).await;
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    assert_eq!(memory_of(&w.live(&name).await.1), 8 * GIB);
}

/// The status of a pod whose daemon was killed for want of memory and, unless `down`, runs again.
fn killed(restarts: u32, at: &str, down: bool) -> Value {
    let end = json!({"terminated": {"reason": "OOMKilled", "exitCode": 137, "finishedAt": at}});
    let (state, last) = if down {
        (end, json!({}))
    } else {
        (json!({"running": {}}), end)
    };
    json!({"phase": "Running", "containerStatuses": [
        {"name": "daemon", "restartCount": restarts, "state": state, "lastState": last}]})
}

/// #2996 FR-002, T021: the end of a worker's container is in the instance's status with the limit
/// it ran with, also after its pod and a pod after it.
#[tokio::test]
async fn the_status_says_how_the_container_ended_and_how_often_it_started_again() {
    let w = world(Retention::Delete);
    w.store.put_settings(VALUES, memory("4Gi"));
    let (name, pod) = w.runs("w1").await;
    assert_eq!(status_of(&w, &name).last_termination, None);
    assert_eq!(status_of(&w, &name).restarts, Some(0));

    let ten = "2026-12-25T10:00:00Z";
    w.cluster.set_status_of(&pod, killed(1, ten, false));
    w.passes(1).await;
    let status = status_of(&w, &name);
    let end = status.last_termination.clone().unwrap();
    assert_eq!(
        (end.reason, end.exit_code),
        (EndReason::OutOfMemory, Some(137))
    );
    assert_eq!((end.finished_at.as_str(), end.restart_count), (ten, 1));
    assert_eq!(
        (&end.pod_name, end.memory_limit.as_str()),
        (&pod, "4294967296")
    );
    assert_eq!(status.restarts, Some(1));

    w.kill(&pod).await;
    w.passes(3).await;
    let next = status_of(&w, &name);
    assert_ne!(next.pod_name.as_ref(), Some(&pod));
    assert_eq!(next.last_termination, Some(end.clone()));
    assert_eq!(next.restarts, Some(2), "the replaced pod counts too");

    // A start that fails keeps them.
    *w.tokens.down.lock().unwrap() = true;
    w.store.put_settings(VALUES, memory("8Gi"));
    w.kill(&next.pod_name.unwrap()).await;
    w.passes(1).await;
    let failed = status_of(&w, &name);
    assert_eq!(failed.reason, Some(Reason::EnrollmentTokenUnavailable));
    assert_eq!(
        (failed.last_termination, failed.restarts.is_some()),
        (Some(end), true)
    );
}

/// The pod that was evicted is no current pod any more, and how it ended is told all the same.
#[tokio::test]
async fn an_eviction_is_told_also_when_another_pod_has_taken_its_place() {
    let w = world(Retention::Delete);
    let (name, pod) = w.runs("w1").await;
    let evicted = json!({"phase": "Failed", "reason": "Evicted", "conditions": [
        {"type": "DisruptionTarget", "status": "True", "lastTransitionTime": "2026-12-25T10:00:00Z"}]});
    w.cluster.set_status_of(&pod, evicted);
    w.passes(3).await;
    let status = status_of(&w, &name);
    let end = status.last_termination.unwrap();
    assert_eq!((end.reason, end.pod_name), (EndReason::Evicted, pod));
}

/// What the pod says is kept also while the workload cannot be written.
#[tokio::test]
async fn an_end_that_is_seen_while_the_workload_cannot_be_written_is_told() {
    let w = world(Retention::Delete);
    w.store.put_settings(VALUES, memory("4Gi"));
    let (name, pod) = w.runs("w1").await;
    w.cluster.refuse_pods(Some("exceeded quota: pods"));
    let evicted = json!({"phase": "Failed", "reason": "Evicted", "conditions": [
        {"type": "DisruptionTarget", "status": "True", "lastTransitionTime": "2026-12-25T10:00:00Z"}],
        "containerStatuses": [{"name": "daemon", "restartCount": 2, "state": {}}]});
    w.cluster.set_status_of(&pod, evicted);
    *w.tokens.down.lock().unwrap() = true;
    w.store.put_settings(VALUES, memory("8Gi"));
    w.passes(1).await;
    let status = status_of(&w, &name);
    assert_eq!(status.reason, Some(Reason::EnrollmentTokenUnavailable));
    let end = status.last_termination.expect("the end is told");
    assert_eq!((end.reason, end.pod_name), (EndReason::Evicted, pod));
    assert_eq!(status.restarts, Some(2));
}

/// What the listener logged while the guard of [`Log::capture`] lived.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Log {
    fn capture(&self) -> tracing::subscriber::DefaultGuard {
        let log = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || log.clone())
            .finish();
        crate::log_capture::set_default(subscriber)
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

/// #3143: a template's processor limit may be above its request; the pods of both roles get both as
/// written, and a worker's pod is not held at its gate.
#[tokio::test]
async fn a_processor_limit_above_the_request_reaches_the_pods_of_both_roles() {
    let w = world(Retention::Delete);
    let mut apart = template(Retention::Delete);
    for role in [&mut apart.roles.coordinator, &mut apart.roles.worker] {
        role.cpu.requests = "1".into();
        role.cpu.limits = Some("4".into());
    }
    w.store.put_template("default", 2, apart);
    w.store.put_settings(VALUES, values(json!({})));
    let coordinator = w.store.create(coordinator("d1"));
    let worker = w.store.create(worker("w1"));
    w.passes(3).await;
    for name in [&coordinator, &worker] {
        assert_eq!(w.phase(name), Some((Phase::Ready, None)), "{name}");
        let pod = w.live(name).await.1;
        assert!(!gated(&pod), "{pod}");
        let resources = &pod["spec"]["containers"][0]["resources"];
        let cpu = [&resources["requests"]["cpu"], &resources["limits"]["cpu"]];
        assert_eq!(cpu, ["1000m", "4000m"], "{name}");
    }
}

/// #3139: a daemon held back by an invalid template is told which rule it breaks.
#[tokio::test]
async fn an_invalid_template_names_the_broken_rule_in_the_status_and_the_log() {
    const RULE: &str = "roles.worker.cpu.limits must be a quantity not below requests";
    let log = Log::default();
    let _guard = log.capture();
    let w = world(Retention::Delete);
    let waiting = w.store.create(worker("w1"));
    w.passes(1).await;
    assert!(gated(&w.live(&waiting).await.1));
    let mut bad = template(Retention::Delete);
    bad.roles.worker.cpu.requests = "4".into();
    bad.roles.worker.cpu.limits = Some("1".into());
    w.store.put_template("default", 2, bad);
    w.store.put_settings(VALUES, memory("8Gi"));
    let new = w.store.create(coordinator("d2"));
    w.passes(2).await;
    for (name, phase) in [(&waiting, Phase::Starting), (&new, Phase::Pending)] {
        assert_eq!(w.phase(name), Some((phase, Some(Reason::TemplateInvalid))));
        let message = status_of(&w, name).message.unwrap_or_default();
        assert!(message.contains(RULE), "{name}: {message}");
        let text = log.text();
        let said = |line: &&str| line.contains(name.as_str()) && line.contains(RULE);
        assert_eq!(text.lines().filter(said).count(), 1, "{name}: {text}");
    }
}

/// #3079: a worker told to keep its last size gets a pod of it, and one of the values in force
/// once it is no longer told to.
#[tokio::test]
async fn a_kept_worker_gets_a_pod_of_its_last_size_until_the_flag_is_dropped() {
    let w = world(Retention::Delete);
    w.store.put_settings(VALUES, memory("2Gi"));
    let (name, pod) = w.runs("w1").await;
    w.store.put_settings(VALUES, memory("8Gi"));
    w.store.keep_last_size(&name, true);
    w.kill(&pod).await;
    w.passes(4).await;
    assert_eq!(memory_of(&w.live(&name).await.1), 2 * GIB);
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));

    w.store.keep_last_size(&name, false);
    w.passes(3).await;
    let pod = w.live(&name).await.0;
    w.kill(&pod).await;
    w.passes(4).await;
    assert_eq!(memory_of(&w.live(&name).await.1), 8 * GIB);
}
