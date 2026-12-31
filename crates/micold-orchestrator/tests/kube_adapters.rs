//! The kube-backed adapters of #2689 against a canned API server (`tower::service_fn` behind
//! `kube::Client`): the listener's `KubeStore` and `KubeLease`, and the orchestrator's
//! `KubeInstances` under the `crd` provisioner. Each test checks the requests sent and how the
//! answers (and API errors) are read.

use std::sync::{Arc, Mutex};

use micold_core::fleet::daemon_instance::names::{instance_name, FINALIZER};
use micold_core::fleet::daemon_instance::WorkerSettingsRef;
use micold_core::fleet::daemon_instance::{DaemonInstanceStatus, Phase};
use micold_core::fleet::provisioning::{
    KindSettings, KubernetesSettings, ProvisionKind, ProvisionState,
};
use micold_orchestrator::fleet::listener::lease::{
    try_lead, KubeLease, LeaseApi, LeaseRecord, MemoryLease,
};
use micold_orchestrator::fleet::listener::store::{InstanceStore, KubeStore};
use micold_orchestrator::fleet::provisioned_store::{Desired, MadeFor, ProvisionedRow};
use micold_orchestrator::fleet::provisioning::crd::{
    CrdBounds, CrdProvisioner, InstanceApi, InstanceError, KeepLastSizeError, KubeInstances,
};
use micold_orchestrator::fleet::provisioning::worker_settings::{
    KubeWorkerSettings, SettingsError, WorkerSettingsApi,
};
use micold_orchestrator::fleet::provisioning::{CreatedResource, Provisioner, TargetState};
use serde_json::{json, Value};

/// One request the fake API server saw: method, path and query, body.
type Request = (String, String, String);

/// Answers each request with `(status, body)` from `answer`, and records it.
struct FakeApi {
    seen: Arc<Mutex<Vec<Request>>>,
    client: kube::Client,
}

impl FakeApi {
    fn new(answer: impl Fn(&str, &str, &Value) -> (u16, Value) + Send + Sync + 'static) -> Self {
        let seen: Arc<Mutex<Vec<Request>>> = Arc::default();
        let (log, answer) = (Arc::clone(&seen), Arc::new(answer));
        let service = tower::service_fn(move |request: http::Request<kube::client::Body>| {
            let (log, answer) = (Arc::clone(&log), Arc::clone(&answer));
            async move {
                let (parts, body) = request.into_parts();
                let body = String::from_utf8(body.collect_bytes().await.unwrap().to_vec()).unwrap();
                let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                let (method, uri) = (parts.method.to_string(), parts.uri.to_string());
                let (status, reply) = answer(&method, &uri, &parsed);
                log.lock().unwrap().push((method, uri, body));
                Ok::<_, std::convert::Infallible>(
                    http::Response::builder()
                        .status(status)
                        .header("content-type", "application/json")
                        .body(kube::client::Body::from(reply.to_string().into_bytes()))
                        .unwrap(),
                )
            }
        });
        Self {
            seen,
            client: kube::Client::new(service, "default"),
        }
    }

    fn seen(&self) -> Vec<Request> {
        self.seen.lock().unwrap().clone()
    }
}

fn api_error(code: u16, reason: &str) -> (u16, Value) {
    (
        code,
        json!({"kind": "Status", "apiVersion": "v1", "status": "Failure",
               "message": reason, "reason": reason, "code": code}),
    )
}

fn spec_json(id: &str) -> Value {
    json!({"templateRef": {"name": "default"}, "role": "coordinator",
           "daemonId": id, "displayName": format!("coord {id}")})
}

fn template_json() -> Value {
    json!({"image": "micold-daemon:local",
           "roles": {"coordinator": {"cpu": {"requests": "250m"}, "memory": {"requests": "256Mi"}},
                     "worker": {"cpu": {"requests": "100m"}, "memory": {"requests": "128Mi"}}},
           "storage": {"size": "1Gi"}})
}

fn object(kind: &str, name: &str, extra: Value) -> Value {
    let mut o = json!({"apiVersion": "micold.dev/v1alpha1", "kind": kind,
                       "metadata": {"name": name, "uid": format!("uid-{name}"),
                                    "generation": 3, "resourceVersion": "7"}});
    for (k, v) in extra.as_object().unwrap() {
        if k == "metadata" {
            for (mk, mv) in v.as_object().unwrap() {
                o["metadata"][mk] = mv.clone();
            }
        } else {
            o[k] = v.clone();
        }
    }
    o
}

fn list(items: Vec<Value>) -> Value {
    json!({"apiVersion": "v1", "kind": "List", "metadata": {"resourceVersion": "1"}, "items": items})
}

// --- KubeStore ---

#[tokio::test]
async fn kube_store_lists_instances_reading_finalizer_deletion_and_status() {
    let items = vec![
        object(
            "DaemonInstance",
            "micold-d1",
            json!({"spec": spec_json("d1"), "status": {"phase": "Ready", "attempts": 1},
                   "metadata": {"finalizers": [FINALIZER],
                                "deletionTimestamp": "2026-01-01T00:00:00Z"}}),
        ),
        object(
            "DaemonInstance",
            "micold-d2",
            json!({"spec": spec_json("d2")}),
        ),
        object("DaemonInstance", "no-spec", json!({})),
    ];
    let api = FakeApi::new(move |_, _, _| (200, list(items.clone())));
    let store = KubeStore::new(api.client.clone(), "sessions");
    let got = store.instances().await.unwrap();
    assert_eq!(got.len(), 2, "an instance without a spec is skipped");
    assert_eq!(got[0].name, "micold-d1");
    assert_eq!(got[0].uid, "uid-micold-d1");
    assert_eq!(got[0].generation, 3);
    assert!(got[0].deleting && got[0].has_finalizer);
    assert_eq!(got[0].status.as_ref().unwrap().phase, Phase::Ready);
    assert!(!got[1].deleting && !got[1].has_finalizer && got[1].status.is_none());
    let (method, uri, _) = &api.seen()[0];
    assert_eq!(method, "GET");
    assert!(uri.starts_with("/apis/micold.dev/v1alpha1/namespaces/sessions/daemoninstances"));
}

#[tokio::test]
async fn kube_store_lists_templates_that_parse() {
    let items = vec![
        object(
            "DaemonTemplate",
            "default",
            json!({"spec": template_json()}),
        ),
        object("DaemonTemplate", "broken", json!({"spec": {"image": 1}})),
    ];
    let api = FakeApi::new(move |_, _, _| (200, list(items.clone())));
    let store = KubeStore::new(api.client.clone(), "sessions");
    let got = store.templates().await.unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].name, "default");
    assert_eq!(got[0].generation, 3);
    assert_eq!(got[0].spec.image, "micold-daemon:local");
    assert!(api.seen()[0].1.contains("/daemontemplates"));
}

#[tokio::test]
async fn kube_store_list_failures_are_error_strings() {
    let api = FakeApi::new(|_, _, _| api_error(500, "InternalError"));
    let store = KubeStore::new(api.client.clone(), "sessions");
    assert!(store.instances().await.is_err());
    assert!(store.templates().await.is_err());
}

#[tokio::test]
async fn kube_store_applies_the_status_subresource_as_the_listener() {
    let api = FakeApi::new(|_, _, _| (200, object("DaemonInstance", "micold-d1", json!({}))));
    let store = KubeStore::new(api.client.clone(), "sessions");
    let status = DaemonInstanceStatus::new(Phase::Creating);
    store.set_status("micold-d1", &status).await.unwrap();
    let (method, uri, body) = &api.seen()[0];
    assert_eq!(method, "PATCH");
    assert!(uri.contains("/daemoninstances/micold-d1/status"), "{uri}");
    assert!(uri.contains("fieldManager=micold-listener") && uri.contains("force=true"));
    let body: Value = serde_json::from_str(body).unwrap();
    assert_eq!(body["status"]["phase"], "Creating");
    assert_eq!(body["kind"], "DaemonInstance");
}

#[tokio::test]
async fn kube_store_status_failure_is_an_error_string() {
    let api = FakeApi::new(|_, _, _| api_error(404, "NotFound"));
    let store = KubeStore::new(api.client.clone(), "sessions");
    let status = DaemonInstanceStatus::new(Phase::Creating);
    assert!(store.set_status("micold-d1", &status).await.is_err());
}

fn finalizer_api() -> FakeApi {
    FakeApi::new(|method, _, _| match method {
        "GET" => (
            200,
            object(
                "DaemonInstance",
                "micold-d1",
                json!({"metadata": {"finalizers": ["other", FINALIZER]}}),
            ),
        ),
        _ => (200, object("DaemonInstance", "micold-d1", json!({}))),
    })
}

#[tokio::test]
async fn kube_store_adds_the_finalizer_once_keeping_others_and_the_version() {
    let api = finalizer_api();
    let store = KubeStore::new(api.client.clone(), "sessions");
    store.set_finalizer("micold-d1", true).await.unwrap();
    let seen = api.seen();
    assert_eq!(seen[1].0, "PATCH");
    let body: Value = serde_json::from_str(&seen[1].2).unwrap();
    assert_eq!(body["metadata"]["finalizers"], json!(["other", FINALIZER]));
    assert_eq!(body["metadata"]["resourceVersion"], "7");
}

#[tokio::test]
async fn kube_store_removes_only_its_finalizer() {
    let api = finalizer_api();
    let store = KubeStore::new(api.client.clone(), "sessions");
    store.set_finalizer("micold-d1", false).await.unwrap();
    let body: Value = serde_json::from_str(&api.seen()[1].2).unwrap();
    assert_eq!(body["metadata"]["finalizers"], json!(["other"]));
}

#[tokio::test]
async fn kube_store_finalizer_fails_when_the_instance_cannot_be_read() {
    let api = FakeApi::new(|_, _, _| api_error(404, "NotFound"));
    let store = KubeStore::new(api.client.clone(), "sessions");
    assert!(store.set_finalizer("micold-d1", true).await.is_err());
    assert_eq!(api.seen().len(), 1, "no patch without a read");
}

// --- KubeLease ---

fn lease_json(holder: &str, renew: &str, version: &str) -> Value {
    json!({"apiVersion": "coordination.k8s.io/v1", "kind": "Lease",
           "metadata": {"name": "micold-listener", "resourceVersion": version},
           "spec": {"holderIdentity": holder, "renewTime": renew, "leaseDurationSeconds": 15}})
}

#[tokio::test]
async fn kube_lease_reads_holder_renew_time_and_version() {
    let api = FakeApi::new(|_, _, _| (200, lease_json("a", "2023-11-14T22:13:20.000000Z", "42")));
    let lease = KubeLease::new(api.client.clone(), "sessions", "micold-listener");
    let got = lease.get().await.unwrap().unwrap();
    assert_eq!(
        got,
        LeaseRecord {
            holder: "a".into(),
            renewed_secs: 1_700_000_000,
            version: Some("42".into()),
        }
    );
    assert!(api.seen()[0]
        .1
        .starts_with("/apis/coordination.k8s.io/v1/namespaces/sessions/leases/micold-listener"));
}

#[tokio::test]
async fn kube_lease_absent_is_none_and_an_error_is_an_error() {
    let api = FakeApi::new(|_, _, _| api_error(404, "NotFound"));
    let lease = KubeLease::new(api.client.clone(), "sessions", "micold-listener");
    assert_eq!(lease.get().await.unwrap(), None);
    let api = FakeApi::new(|_, _, _| api_error(500, "InternalError"));
    let lease = KubeLease::new(api.client.clone(), "sessions", "micold-listener");
    assert!(lease.get().await.is_err());
}

#[tokio::test]
async fn kube_lease_creates_a_new_lease_and_replaces_a_held_one() {
    let api = FakeApi::new(|method, _, body| {
        let mut reply = body.clone();
        reply["metadata"]["resourceVersion"] = json!("1");
        match method {
            "POST" | "PUT" => (200, reply),
            _ => api_error(404, "NotFound"),
        }
    });
    let lease = KubeLease::new(api.client.clone(), "sessions", "micold-listener");
    assert!(try_lead(&lease, "a", 1_700_000_000).await);
    let seen = api.seen();
    assert_eq!(seen[1].0, "POST");
    assert!(seen[1]
        .1
        .starts_with("/apis/coordination.k8s.io/v1/namespaces/sessions/leases?"));
    let body: Value = serde_json::from_str(&seen[1].2).unwrap();
    assert_eq!(body["spec"]["holderIdentity"], "a");
    assert_eq!(body["spec"]["leaseDurationSeconds"], 15);
    assert_eq!(body["spec"]["renewTime"], "2023-11-14T22:13:20.000000Z");

    let record = LeaseRecord {
        holder: "a".into(),
        renewed_secs: 1_700_000_005,
        version: Some("9".into()),
    };
    lease.put(&record).await.unwrap();
    let seen = api.seen();
    assert_eq!(seen[2].0, "PUT");
    assert!(seen[2].1.contains("/leases/micold-listener"));
    let body: Value = serde_json::from_str(&seen[2].2).unwrap();
    assert_eq!(body["metadata"]["resourceVersion"], "9");
}

#[tokio::test]
async fn kube_lease_conflict_loses_the_lead() {
    let api = FakeApi::new(|method, _, _| match method {
        "GET" => (200, lease_json("b", "2000-01-01T00:00:00.000000Z", "3")),
        _ => api_error(409, "Conflict"),
    });
    let lease = KubeLease::new(api.client.clone(), "sessions", "micold-listener");
    assert!(
        !try_lead(&lease, "a", 1_700_000_000).await,
        "expired, but the write lost"
    );
    assert_eq!(api.seen()[1].0, "PUT");
}

// --- KubeInstances and the crd provisioner over it ---

#[tokio::test]
async fn kube_instances_create_posts_the_spec_as_the_orchestrator() {
    let api = FakeApi::new(|_, _, body| (201, body.clone()));
    let instances = KubeInstances::new(api.client.clone(), "sessions");
    let spec = serde_json::from_value(spec_json("d1")).unwrap();
    instances.create("micold-d1", &spec).await.unwrap();
    let (method, uri, body) = &api.seen()[0];
    assert_eq!(method, "POST");
    assert!(uri.contains("/namespaces/sessions/daemoninstances?"));
    assert!(uri.contains("fieldManager=micold-orchestrator"));
    let body: Value = serde_json::from_str(body).unwrap();
    assert_eq!(body["metadata"]["name"], "micold-d1");
    assert_eq!(body["spec"]["daemonId"], "d1");
}

#[tokio::test]
async fn kube_instances_map_api_errors() {
    let spec = serde_json::from_value(spec_json("d1")).unwrap();
    let api = FakeApi::new(|_, _, _| api_error(409, "AlreadyExists"));
    let instances = KubeInstances::new(api.client.clone(), "sessions");
    assert_eq!(
        instances.create("micold-d1", &spec).await,
        Err(InstanceError::AlreadyExists)
    );
    let api = FakeApi::new(|_, _, _| api_error(404, "NotFound"));
    let instances = KubeInstances::new(api.client.clone(), "sessions");
    assert_eq!(
        instances.set_suspended("micold-d1", true).await,
        Err(InstanceError::NotFound)
    );
    assert_eq!(
        instances.delete("micold-d1").await,
        Err(InstanceError::NotFound)
    );
    assert_eq!(instances.get("micold-d1").await.unwrap(), None);
    let api = FakeApi::new(|_, _, _| api_error(500, "InternalError"));
    let instances = KubeInstances::new(api.client.clone(), "sessions");
    assert!(matches!(
        instances.delete("micold-d1").await,
        Err(InstanceError::Other(_))
    ));
    assert!(instances.get("micold-d1").await.is_err());
    assert!(instances.list().await.is_err());
}

#[tokio::test]
async fn kube_instances_get_list_suspend_and_delete() {
    let one = object(
        "DaemonInstance",
        "micold-d1",
        json!({"spec": spec_json("d1"), "status": {"phase": "Starting"}}),
    );
    let reply = one.clone();
    let api = FakeApi::new(
        move |method, uri, _| match (method, uri.contains("micold-d1")) {
            ("GET", false) => (
                200,
                list(vec![
                    reply.clone(),
                    object("DaemonInstance", "x", json!({})),
                ]),
            ),
            ("DELETE", _) => (
                200,
                json!({"kind": "Status", "apiVersion": "v1", "status": "Success"}),
            ),
            _ => (200, reply.clone()),
        },
    );
    let instances = KubeInstances::new(api.client.clone(), "sessions");
    let view = instances.get("micold-d1").await.unwrap().unwrap();
    assert_eq!(view.spec.daemon_id, "d1");
    assert_eq!(view.generation, 3);
    assert_eq!(view.status.unwrap().phase, Phase::Starting);
    let all = instances.list().await.unwrap();
    assert_eq!(all.len(), 1, "an instance without a spec is skipped");
    assert_eq!(all[0].0, "micold-d1");
    instances.set_suspended("micold-d1", true).await.unwrap();
    instances.delete("micold-d1").await.unwrap();
    let seen = api.seen();
    assert_eq!(seen[2].0, "PATCH");
    let body: Value = serde_json::from_str(&seen[2].2).unwrap();
    assert_eq!(body, json!({"spec": {"suspended": true}}));
    assert_eq!(seen[3].0, "DELETE");
    assert!(seen[3].1.contains("/daemoninstances/micold-d1"));
}

fn row(id: &str) -> ProvisionedRow {
    ProvisionedRow {
        made_for: MadeFor::Owner,
        id: id.to_owned(),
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

fn provisioner(api: &FakeApi) -> CrdProvisioner {
    CrdProvisioner::new(
        Arc::new(KubeInstances::new(api.client.clone(), "sessions")),
        Arc::new(MemoryLease::default()),
        "default",
        CrdBounds::default(),
        Arc::new(|| 1_000_000),
    )
}

#[tokio::test]
async fn crd_stop_remove_and_rollback_treat_a_missing_instance_as_done() {
    let api = FakeApi::new(|_, _, _| api_error(404, "NotFound"));
    let p = provisioner(&api);
    let daemon = row("d1");
    p.stop(&daemon).await.unwrap();
    p.remove(&daemon).await.unwrap();
    assert_eq!(p.state(&daemon).await, TargetState::Absent);
    let created = [CreatedResource {
        kind: "daemoninstance".into(),
        name: instance_name("d1"),
    }];
    p.rollback(&daemon, &created).await.unwrap();
    p.rollback(&daemon, &[]).await.unwrap();
    assert_eq!(
        api.seen().len(),
        4,
        "a rollback of nothing created sends nothing"
    );
}

#[tokio::test]
async fn crd_stop_remove_and_rollback_fail_on_an_api_error() {
    let api = FakeApi::new(|_, _, _| api_error(500, "InternalError"));
    let p = provisioner(&api);
    let daemon = row("d1");
    assert!(p.stop(&daemon).await.is_err());
    assert!(p.remove(&daemon).await.is_err());
    assert_eq!(p.state(&daemon).await, TargetState::Unknown);
    let created = [CreatedResource {
        kind: "daemoninstance".into(),
        name: instance_name("d1"),
    }];
    assert_eq!(
        p.rollback(&daemon, &created).await,
        Err(vec![instance_name("d1")])
    );
}

#[tokio::test]
async fn crd_state_is_present_only_for_its_own_daemon_id() {
    let api = FakeApi::new(|_, _, _| {
        (
            200,
            object(
                "DaemonInstance",
                "micold-d1",
                json!({"spec": spec_json("d1")}),
            ),
        )
    });
    let p = provisioner(&api);
    assert_eq!(p.state(&row("d1")).await, TargetState::Present);
    assert_eq!(p.state(&row("d2")).await, TargetState::Absent);
    assert_eq!(p.kind(), ProvisionKind::Kubernetes);
    assert_eq!(
        p.will_delete(&row("d1")),
        vec![format!("daemon instance {}", instance_name("d1"))]
    );
}

/// #3079: the flag is one field of a merge patch, and the answer has to hold it.
#[tokio::test]
async fn kube_instances_set_keep_last_size_with_a_patch_of_that_field_alone() {
    let api = FakeApi::new(|_, _, patch| {
        let mut spec = spec_json("d1");
        spec["keepLastSize"] = patch["spec"]["keepLastSize"].clone();
        let done = object("DaemonInstance", "micold-d1", json!({"spec": spec}));
        (200, done)
    });
    let instances = KubeInstances::new(api.client.clone(), "sessions");
    for keep in [true, false] {
        assert_eq!(
            instances.set_keep_last_size("micold-d1", keep).await,
            Ok(())
        );
    }
    for (request, keep) in api.seen().into_iter().zip([true, false]) {
        let (method, uri, body) = request;
        assert_eq!(method, "PATCH");
        assert!(uri.contains("/daemoninstances/micold-d1"));
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body, json!({"spec": {"keepLastSize": keep}}));
    }
}

/// #3079: an older CRD drops the field and answers 200, which is a refusal; dropping it is no
/// loss where the field was to be unset.
#[tokio::test]
async fn a_keep_last_size_that_an_old_crd_dropped_is_a_refusal() {
    let one = object(
        "DaemonInstance",
        "micold-d1",
        json!({"spec": spec_json("d1")}),
    );
    let api = FakeApi::new(move |_, _, _| (200, one.clone()));
    let instances = KubeInstances::new(api.client.clone(), "sessions");
    let done = instances.set_keep_last_size("micold-d1", true).await;
    assert!(
        matches!(&done, Err(KeepLastSizeError::Refused(why)) if why.contains("CRD")),
        "{done:?}"
    );
    assert_eq!(
        instances.set_keep_last_size("micold-d1", false).await,
        Ok(())
    );
}

#[tokio::test]
async fn a_keep_last_size_is_refused_or_unclear_by_the_status_of_the_answer() {
    for (code, refused) in [
        (400, true),
        (403, true),
        (404, true),
        (409, true),
        (422, true),
        (408, false),
        (429, false),
        (500, false),
        (503, false),
        (504, false),
    ] {
        let api = FakeApi::new(move |_, _, _| api_error(code, "No"));
        let instances = KubeInstances::new(api.client.clone(), "sessions");
        let done = instances.set_keep_last_size("micold-d1", true).await;
        let got = matches!(done, Err(KeepLastSizeError::Refused(_)));
        assert!(done.is_err(), "{code}");
        assert_eq!(got, refused, "{code}: {done:?}");
    }
    // A connection that breaks, or a time-out, says nothing about the patch.
    let service = tower::service_fn(|_: http::Request<kube::client::Body>| async {
        Err::<http::Response<kube::client::Body>, _>(std::io::Error::from(
            std::io::ErrorKind::TimedOut,
        ))
    });
    let instances = KubeInstances::new(kube::Client::new(service, "default"), "sessions");
    let done = instances.set_keep_last_size("micold-d1", true).await;
    assert!(
        matches!(done, Err(KeepLastSizeError::Unclear(_))),
        "{done:?}"
    );
}

// --- KubeWorkerSettings (#2996) ---

#[tokio::test]
async fn kube_instances_are_given_the_reference_with_a_patch_of_that_field_alone() {
    let api = FakeApi::new(|_, _, patch| {
        let mut spec = spec_json("d1");
        spec["workerSettingsRef"] = patch["spec"]["workerSettingsRef"].clone();
        let done = object("DaemonInstance", "micold-d1", json!({"spec": spec}));
        (200, done)
    });
    let instances = KubeInstances::new(api.client.clone(), "sessions");
    let settings = WorkerSettingsRef {
        name: "project-1".into(),
    };
    let done = instances.set_worker_settings("micold-d1", &settings).await;
    assert_eq!(done, Ok(()));
    let (method, uri, body) = &api.seen()[0];
    assert_eq!(method, "PATCH");
    assert!(uri.contains("/daemoninstances/micold-d1"));
    let body: Value = serde_json::from_str(body).unwrap();
    assert_eq!(
        body,
        json!({"spec": {"workerSettingsRef": {"name": "project-1"}}})
    );
}

/// An API server with the CRD of before #2996 drops the field and answers 200.
#[tokio::test]
async fn kube_instances_report_a_reference_that_an_old_crd_dropped() {
    let one = object(
        "DaemonInstance",
        "micold-d1",
        json!({"spec": spec_json("d1")}),
    );
    let api = FakeApi::new(move |_, _, _| (200, one.clone()));
    let instances = KubeInstances::new(api.client.clone(), "sessions");
    let settings = WorkerSettingsRef {
        name: "project-1".into(),
    };
    let done = instances.set_worker_settings("micold-d1", &settings).await;
    assert!(
        matches!(&done, Err(InstanceError::Other(why)) if why.contains("CRD")),
        "{done:?}"
    );
}

/// #2996: only an object that is not there is no value; the listener holds a worker's pod for one
/// that cannot be read or understood.
#[tokio::test]
async fn kube_store_tells_no_values_from_values_that_are_not_read() {
    let one = object(
        "WorkerSettings",
        "project-1",
        json!({"spec": {"project": "p", "memory": {"value": "8Gi"}}}),
    );
    let bad = object("WorkerSettings", "project-1", json!({"spec": {}}));
    let answers = [
        (200, one),
        api_error(404, "NotFound"),
        api_error(500, "InternalError"),
        (200, bad),
    ];
    let mut read = Vec::new();
    for answer in answers {
        let api = FakeApi::new(move |_, _, _| answer.clone());
        let store = KubeStore::new(api.client.clone(), "sessions");
        let values = store.worker_settings("project-1").await;
        read.push(values.map(|v| v.and_then(|v| v.memory).map(|m| m.value)));
    }
    assert_eq!(read[..2], [Ok(Some("8Gi".to_owned())), Ok(None)]);
    assert!(read[2].is_err() && read[3].is_err(), "{read:?}");
}

#[tokio::test]
async fn kube_worker_settings_are_read_made_patched_at_a_version_and_deleted() {
    let one = object(
        "WorkerSettings",
        "project-1",
        json!({"spec": {"project": "p", "memory": {"value": "8Gi"}}}),
    );
    let api = FakeApi::new(move |method, _, _| match method {
        "DELETE" => (
            200,
            json!({"kind": "Status", "apiVersion": "v1", "status": "Success"}),
        ),
        _ => (200, one.clone()),
    });
    let settings = KubeWorkerSettings::new(api.client.clone(), "sessions");
    let view = settings.get("project-1").await.unwrap().unwrap();
    assert_eq!(view.spec.project, "p");
    assert_eq!(view.spec.memory.as_ref().unwrap().value, "8Gi");
    settings.create("project-1", &view.spec).await.unwrap();
    let change = json!({"memory": null});
    settings.patch("project-1", "7", &change).await.unwrap();
    settings.fence("project-1", "8", "c1").await.unwrap();
    settings.delete("project-1").await.unwrap();

    let seen = api.seen();
    let path = "/apis/micold.dev/v1alpha1/namespaces/sessions/workersettings";
    assert!(
        seen.iter().all(|(_, uri, _)| uri.contains(path)),
        "{seen:?}"
    );
    assert!(seen[1].1.contains("fieldManager=micold-orchestrator"));
    let made: Value = serde_json::from_str(&seen[1].2).unwrap();
    assert!(
        !seen[1].1.contains("dryRun"),
        "it holds what every release has"
    );
    assert!(
        seen[2].1.contains("fieldValidation=Strict"),
        "a cluster that does not know a field says so: {}",
        seen[2].1
    );
    assert_eq!(made["kind"], "WorkerSettings");
    assert_eq!(
        made["spec"],
        json!({"project": "p", "memory": {"value": "8Gi"}})
    );
    let patched: Value = serde_json::from_str(&seen[2].2).unwrap();
    assert_eq!(
        patched,
        json!({"metadata": {"resourceVersion": "7"}, "spec": {"memory": null}})
    );
    let fenced: Value = serde_json::from_str(&seen[3].2).unwrap();
    assert_eq!(
        fenced,
        json!({"metadata": {"resourceVersion": "8", "annotations": {"micold.dev/fence": "c1"}}})
    );
    assert_eq!(seen[4].0, "DELETE");
}

/// #3110, research R8: a cluster whose resource is older drops the memory request without a word, so
/// the first write is tried before.
#[tokio::test]
async fn a_memory_request_that_the_cluster_would_drop_is_refused() {
    let spec = json!({"project": "p", "memoryRequest": {"value": "4Gi"}});
    let of = serde_json::from_value(spec.clone()).unwrap();
    for knows in [true, false] {
        let kept = if knows {
            spec.clone()
        } else {
            json!({"project": "p"})
        };
        let one = object("WorkerSettings", "project-1", json!({ "spec": kept }));
        let api = FakeApi::new(move |_, _, _| (200, one.clone()));
        let settings = KubeWorkerSettings::new(api.client.clone(), "sessions");
        let made = settings.create("project-1", &of).await;
        let seen = api.seen();
        assert!(seen[0].1.contains("dryRun=All"), "{seen:?}");
        if knows {
            assert_eq!((made, seen.len()), (Ok(()), 2));
            assert!(!seen[1].1.contains("dryRun"), "{seen:?}");
        } else {
            assert_eq!(seen.len(), 1, "nothing is written");
            assert!(
                matches!(&made, Err(SettingsError::Refused(why)) if why.contains("memoryRequest")),
                "{made:?}"
            );
        }
    }
}

#[tokio::test]
async fn kube_worker_settings_tell_absent_from_not_read() {
    let spec = serde_json::from_value(json!({"project": "p"})).unwrap();
    let api = FakeApi::new(|_, _, _| api_error(409, "Conflict"));
    let settings = KubeWorkerSettings::new(api.client.clone(), "sessions");
    let conflict = Err(SettingsError::Conflict);
    assert_eq!(settings.create("project-1", &spec).await, conflict);
    let api = FakeApi::new(|_, _, _| api_error(404, "NotFound"));
    let settings = KubeWorkerSettings::new(api.client.clone(), "sessions");
    assert_eq!(settings.get("project-1").await, Ok(None));
    let gone = Err(SettingsError::NotFound);
    assert_eq!(settings.patch("project-1", "1", &json!({})).await, gone);
    assert_eq!(settings.delete("project-1").await, gone);
    // There is nothing to be absent before it is made: the kind is.
    let made = settings.create("project-1", &spec).await;
    assert!(
        matches!(&made, Err(SettingsError::Refused(why)) if why.contains("WorkerSettings")),
        "{made:?}"
    );
    let api = FakeApi::new(|_, _, _| api_error(500, "InternalError"));
    let settings = KubeWorkerSettings::new(api.client.clone(), "sessions");
    assert!(settings.get("project-1").await.is_err());
    // Only an answer that says so means that nothing was written.
    for (code, refused) in [(403, true), (422, true), (429, false), (500, false)] {
        let api = FakeApi::new(move |_, _, _| api_error(code, "No"));
        let settings = KubeWorkerSettings::new(api.client.clone(), "sessions");
        let wrote = settings.patch("project-1", "1", &json!({})).await;
        assert_eq!(
            matches!(wrote, Err(SettingsError::Refused(_))),
            refused,
            "{code}: {wrote:?}"
        );
    }
    let bad = object("WorkerSettings", "project-1", json!({"spec": {}}));
    let api = FakeApi::new(move |_, _, _| (200, bad.clone()));
    let settings = KubeWorkerSettings::new(api.client.clone(), "sessions");
    let read = settings.get("project-1").await;
    assert!(read.is_err_and(|e| e.contains("do not parse")));
}
