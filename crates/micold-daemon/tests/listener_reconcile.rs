//! The listener's executor against `FakeCluster` and the in-memory store (#2689, plan Testing):
//! create, repair after a pod delete, worker left alone, two listeners make one pod, delete while
//! the listener is down then resumed, retention `keep`, suspend then resume on the same claim,
//! token endpoint unavailable then available, already enrolled builds no enrol Secret.

use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use micold_core::daemon_instance::{
    DaemonInstanceSpec, DaemonTemplateSpec, ParentRef, Phase, Reason, Retention, Role, TemplateRef,
};
use micold_daemon::listener::executor::Executor;
use micold_daemon::listener::lease::{try_lead, MemoryLease, DURATION_SECS};
use micold_daemon::listener::run::Listener;
use micold_daemon::listener::store::MemoryStore;
use micold_daemon::listener::token_client::{TokenAnswer, TokenSource, Unavailable};
use micold_daemon::listener::ListenerConfig;
use micold_daemon::orchestrator::provisioning::cluster::{Cluster, ObjectKind};
use micold_daemon::orchestrator::provisioning::fake_cluster::FakeCluster;
use serde_json::json;

#[derive(Default)]
struct Tokens {
    down: Mutex<bool>,
    enrolled: Mutex<bool>,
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
            "coordinator": {"cpuMilli": 250, "memoryBytes": 268435456},
            "worker": {"cpuMilli": 100, "memoryBytes": 134217728}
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
        helper_image: "alpine/git".into(),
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
        suspended: false,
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
}

#[tokio::test]
async fn an_instance_gets_secrets_volume_and_a_pod_and_becomes_ready() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    assert!(w.has(ObjectKind::Pod, "micold-d1"));
    assert!(w.has(ObjectKind::Pvc, "micold-d1-data"));
    assert!(w.has(ObjectKind::Secret, "micold-d1-config"));
    assert!(w.has(ObjectKind::Secret, "micold-d1-enroll"));
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    let pod = w.cluster.body(ObjectKind::Pod, "micold-d1").unwrap();
    assert_eq!(
        pod["metadata"]["labels"]["micold.dev/instance"],
        "micold-d1"
    );
    assert_eq!(
        pod["metadata"]["ownerReferences"][0]["kind"],
        "DaemonInstance"
    );
    let status = serde_json::to_string(&w.store.get(&name).unwrap().status).unwrap();
    assert!(!status.contains("secret-token-value"), "FR-012: {status}");
}

#[tokio::test]
async fn a_deleted_pod_is_made_again_on_the_same_volume() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    w.cluster
        .delete(ObjectKind::Pod, "micold-d1", None)
        .await
        .unwrap();
    w.passes(2).await;
    assert!(w.has(ObjectKind::Pod, "micold-d1"));
    assert_eq!(w.phase(&name), Some((Phase::Ready, None)));
    let pvc_creates = w
        .cluster
        .calls()
        .iter()
        .filter(|c| c.starts_with("create persistentvolumeclaims"))
        .count();
    assert_eq!(pvc_creates, 1, "{:?}", w.cluster.calls());
}

#[tokio::test]
async fn a_worker_is_left_alone() {
    let w = world(Retention::Delete);
    let mut spec = coordinator("w1");
    spec.role = Role::Worker;
    spec.parent = Some(ParentRef {
        name: "micold-d1".into(),
    });
    let name = w.store.create(spec);
    w.passes(2).await;
    assert!(w.cluster.names(ObjectKind::Pod).is_empty());
    assert_eq!(
        w.phase(&name),
        Some((Phase::Pending, Some(Reason::Unsupported)))
    );
}

#[tokio::test]
async fn two_listeners_over_one_store_make_one_pod() {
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
    let pod_creates = w
        .cluster
        .calls()
        .iter()
        .filter(|c| c.starts_with("create pods"))
        .count();
    assert_eq!(pod_creates, 1);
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
    for kind in [ObjectKind::Pod, ObjectKind::Pvc, ObjectKind::Secret] {
        assert!(w.cluster.names(kind).is_empty(), "{kind:?} left");
    }
}

#[tokio::test]
async fn retention_keep_leaves_the_volume() {
    let w = world(Retention::Keep);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    w.store.delete(&name);
    w.passes(3).await;
    assert!(w.store.get(&name).is_none());
    assert!(w.cluster.names(ObjectKind::Pod).is_empty());
    assert!(w.cluster.names(ObjectKind::Secret).is_empty());
    assert!(w.has(ObjectKind::Pvc, "micold-d1-data"));
}

#[tokio::test]
async fn suspend_then_resume_reuses_the_volume() {
    let w = world(Retention::Delete);
    let name = w.store.create(coordinator("d1"));
    w.passes(2).await;
    w.store.suspend(&name, true);
    w.passes(2).await;
    assert!(!w.has(ObjectKind::Pod, "micold-d1"));
    assert!(w.has(ObjectKind::Pvc, "micold-d1-data"));
    assert_eq!(w.phase(&name), Some((Phase::Suspended, None)));
    w.store.suspend(&name, false);
    w.passes(2).await;
    assert!(w.has(ObjectKind::Pod, "micold-d1"));
    let pvc_creates = w
        .cluster
        .calls()
        .iter()
        .filter(|c| c.starts_with("create persistentvolumeclaims"))
        .count();
    assert_eq!(pvc_creates, 1);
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
    *w.tokens.enrolled.lock().unwrap() = true;
    w.store.create(coordinator("d1"));
    w.passes(2).await;
    assert!(w.has(ObjectKind::Pod, "micold-d1"));
    assert!(!w.has(ObjectKind::Secret, "micold-d1-enroll"));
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
    assert_eq!(w.cluster.names(ObjectKind::Pod).len(), 2);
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
}
