//! The REST adapter against a stub HTTP server (#1957, T028): the ServiceAccount token is read at
//! call time, the namespace is pinned, denials are named and a delete carries the UID precondition.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use micold_orchestrator::fleet::provisioning::cluster::{Cluster, ClusterError, ObjectKind};
use micold_orchestrator::fleet::provisioning::cluster_rest::RestCluster;
use serde_json::{json, Value};

#[derive(Debug, Clone)]
struct Seen {
    method: String,
    path: String,
    auth: String,
    body: String,
}

type Reply = Box<dyn Fn(&Seen) -> (u16, Value) + Send + Sync>;

struct Stub {
    base: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

fn stub(reply: Reply) -> Stub {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut raw = Vec::new();
            let mut chunk = [0u8; 4096];
            let (head_end, length) = loop {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break (0, 0);
                }
                raw.extend_from_slice(&chunk[..n]);
                if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&raw[..at]).to_ascii_lowercase();
                    let length = head
                        .lines()
                        .find_map(|l| {
                            l.strip_prefix("content-length:")
                                .map(|v| v.trim().parse().unwrap_or(0))
                        })
                        .unwrap_or(0usize);
                    break (at + 4, length);
                }
            };
            while head_end > 0 && raw.len() < head_end + length {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&chunk[..n]);
            }
            let text = String::from_utf8_lossy(&raw).to_string();
            let mut lines = text.lines();
            let mut first = lines.next().unwrap_or_default().split(' ');
            let (method, path) = (
                first.next().unwrap_or_default().to_owned(),
                first.next().unwrap_or_default().to_owned(),
            );
            let auth = text
                .lines()
                .find_map(|l| {
                    l.to_ascii_lowercase()
                        .starts_with("authorization:")
                        .then(|| l[14..].trim().to_owned())
                })
                .unwrap_or_default();
            let body = text.split("\r\n\r\n").nth(1).unwrap_or_default().to_owned();
            let seen = Seen {
                method,
                path,
                auth,
                body,
            };
            let (status, json) = reply(&seen);
            log.lock().unwrap().push(seen);
            let payload = json.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
        }
    });
    Stub { base, seen }
}

fn adapter(stub: &Stub, token: &std::path::Path) -> RestCluster {
    RestCluster::new(&stub.base, "sessions", token.to_path_buf(), None)
}

fn token_file(text: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("token");
    std::fs::write(&path, text).unwrap();
    (dir, path)
}

fn object(name: &str, uid: &str) -> Value {
    json!({"metadata": {"name": name, "uid": uid, "labels": {"micold.dev/daemon": "d1"}}, "status": {"phase": "Running"}})
}

#[tokio::test]
async fn the_service_account_token_is_read_at_every_call_and_the_namespace_is_pinned() {
    let stub = stub(Box::new(|_| (200, object("p", "u1"))));
    let (_dir, path) = token_file("first\n");
    let cluster = adapter(&stub, &path);
    let got = cluster.get(ObjectKind::Pod, "p").await.unwrap().unwrap();
    assert_eq!((got.name.as_str(), got.uid.as_str()), ("p", "u1"));
    assert_eq!(got.labels["micold.dev/daemon"], "d1");
    std::fs::write(&path, "second").unwrap();
    cluster.get(ObjectKind::Pvc, "v").await.unwrap();
    let seen = stub.seen.lock().unwrap().clone();
    assert_eq!(seen[0].path, "/api/v1/namespaces/sessions/pods/p");
    assert_eq!(
        seen[1].path,
        "/api/v1/namespaces/sessions/persistentvolumeclaims/v"
    );
    assert_eq!(
        (seen[0].auth.as_str(), seen[1].auth.as_str()),
        ("Bearer first", "Bearer second")
    );
}

/// #2460 C7 under #2794: a claim a pod still uses is `Terminating`, and the listener must see it.
#[tokio::test]
async fn a_deletion_timestamp_reads_as_deleting() {
    let stub = stub(Box::new(|_| {
        let mut claim = object("v", "u1");
        claim["metadata"]["deletionTimestamp"] = json!("2026-12-21T09:57:43Z");
        (200, claim)
    }));
    let (_dir, path) = token_file("t");
    let cluster = adapter(&stub, &path);
    assert!(
        cluster
            .get(ObjectKind::Pvc, "v")
            .await
            .unwrap()
            .unwrap()
            .deleting
    );
    let stub = self::stub(Box::new(|_| (200, object("v", "u1"))));
    let cluster = adapter(&stub, &path);
    assert!(
        !cluster
            .get(ObjectKind::Pvc, "v")
            .await
            .unwrap()
            .unwrap()
            .deleting
    );
}

#[tokio::test]
async fn create_posts_the_object_and_a_missing_object_is_none() {
    let stub = stub(Box::new(|s| {
        if s.method == "POST" {
            (201, object("s", "u2"))
        } else {
            (404, json!({"reason": "NotFound"}))
        }
    }));
    let (_dir, path) = token_file("t");
    let cluster = adapter(&stub, &path);
    let body = json!({"metadata": {"name": "s"}});
    let made = cluster.create(ObjectKind::Secret, &body).await.unwrap();
    assert_eq!(made.uid, "u2");
    assert!(cluster
        .get(ObjectKind::Secret, "gone")
        .await
        .unwrap()
        .is_none());
    let seen = stub.seen.lock().unwrap().clone();
    assert_eq!(
        (seen[0].method.as_str(), seen[0].path.as_str()),
        ("POST", "/api/v1/namespaces/sessions/secrets")
    );
    assert_eq!(serde_json::from_str::<Value>(&seen[0].body).unwrap(), body);
}

#[tokio::test]
async fn denials_are_named() {
    let stub = stub(Box::new(|s| match s.path.as_str() {
        p if p.ends_with("/pods") => (
            403,
            json!({"reason": "Forbidden", "message": "pods is forbidden: cannot create resource \"pods\""}),
        ),
        p if p.ends_with("/persistentvolumeclaims") => (
            403,
            json!({"reason": "Forbidden", "message": "pods \"x\" is forbidden: exceeded quota: q, requested: requests.storage=1Ti"}),
        ),
        p if p.ends_with("/secrets") => (
            409,
            json!({"reason": "AlreadyExists", "message": "secrets \"s\" already exists"}),
        ),
        _ => (
            422,
            json!({"reason": "Invalid", "message": "storageclass.storage.k8s.io \"nope\" not found"}),
        ),
    }));
    let (_dir, path) = token_file("t");
    let cluster = adapter(&stub, &path);
    let body = json!({});
    assert_eq!(
        cluster.create(ObjectKind::Pod, &body).await,
        Err(ClusterError::Forbidden {
            verb: "create".into(),
            resource: "pods".into()
        })
    );
    assert!(matches!(
        cluster.create(ObjectKind::Pvc, &body).await,
        Err(ClusterError::Quota(_))
    ));
    assert_eq!(
        cluster.create(ObjectKind::Secret, &body).await,
        Err(ClusterError::AlreadyExists)
    );
    assert!(
        matches!(cluster.get(ObjectKind::Pod, "other").await, Err(ClusterError::Invalid(m)) if m.contains("storageclass"))
    );
}

#[tokio::test]
async fn a_delete_carries_the_uid_precondition_and_a_missing_object_is_fine() {
    let stub = stub(Box::new(|s| {
        if s.path.ends_with("/gone") {
            (404, json!({}))
        } else {
            (200, json!({}))
        }
    }));
    let (_dir, path) = token_file("t");
    let cluster = adapter(&stub, &path);
    cluster
        .delete(ObjectKind::Pod, "p", Some("u9"))
        .await
        .unwrap();
    cluster.delete(ObjectKind::Pod, "gone", None).await.unwrap();
    let seen = stub.seen.lock().unwrap().clone();
    assert_eq!(seen[0].method, "DELETE");
    assert_eq!(
        serde_json::from_str::<Value>(&seen[0].body).unwrap()["preconditions"]["uid"],
        "u9"
    );
}

/// #2794: the listener's Deployments live in the `apps` group; a patch is a JSON merge patch and
/// the view carries the generation and replicas the workload status is read against.
#[tokio::test]
async fn deployments_are_in_the_apps_group_and_a_patch_is_a_merge_patch() {
    let stub = stub(Box::new(|_| {
        (
            200,
            json!({"metadata": {"name": "micold-d1", "uid": "u3", "generation": 4},
                "spec": {"replicas": 0}, "status": {"observedGeneration": 4}}),
        )
    }));
    let (_dir, path) = token_file("t");
    let cluster = adapter(&stub, &path);
    let got = cluster
        .get(ObjectKind::Deployment, "micold-d1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!((got.generation, got.replicas), (Some(4), Some(0)));
    let patch = json!({"spec": {"replicas": 0}});
    let patched = cluster
        .patch(ObjectKind::Deployment, "micold-d1", &patch)
        .await
        .unwrap();
    assert_eq!(patched.uid, "u3");
    let seen = stub.seen.lock().unwrap().clone();
    assert_eq!(
        seen[0].path,
        "/apis/apps/v1/namespaces/sessions/deployments/micold-d1"
    );
    assert_eq!(
        (seen[1].method.as_str(), seen[1].path.as_str()),
        (
            "PATCH",
            "/apis/apps/v1/namespaces/sessions/deployments/micold-d1"
        )
    );
    assert_eq!(serde_json::from_str::<Value>(&seen[1].body).unwrap(), patch);
}

#[tokio::test]
async fn list_selects_by_label() {
    let stub = stub(Box::new(|_| {
        (200, json!({"items": [object("a", "1"), object("b", "2")]}))
    }));
    let (_dir, path) = token_file("t");
    let cluster = adapter(&stub, &path);
    let found = cluster
        .list(ObjectKind::Pod, "micold.dev/daemon=d1")
        .await
        .unwrap();
    assert_eq!(
        found.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert!(
        stub.seen.lock().unwrap()[0]
            .path
            .contains("labelSelector=micold.dev/daemon%3Dd1")
            || stub.seen.lock().unwrap()[0].path.contains("labelSelector=")
    );
}

#[tokio::test]
async fn an_unreadable_token_or_an_unreachable_cluster_is_an_error_not_a_panic() {
    let stub = stub(Box::new(|_| (200, json!({}))));
    let cluster = adapter(&stub, std::path::Path::new("/nonexistent/token"));
    assert!(matches!(
        cluster.get(ObjectKind::Pod, "p").await,
        Err(ClusterError::Other(_))
    ));
    let (_dir, path) = token_file("t");
    let down = RestCluster::new("http://127.0.0.1:1", "sessions", path, None);
    assert!(matches!(
        down.get(ObjectKind::Pod, "p").await,
        Err(ClusterError::Other(_))
    ));
}

/// #2996: which pod is the newest, what it is made from, and by when it had to be gone.
#[tokio::test]
async fn a_pod_is_read_with_its_age_its_annotations_and_its_time_to_go() {
    let (_dir, token) = token_file("t1");
    let stub = stub(Box::new(|_| {
        let mut pod = object("p", "u1");
        pod["metadata"]["creationTimestamp"] = json!("2026-12-25T10:00:00Z");
        pod["metadata"]["deletionTimestamp"] = json!("2026-12-25T10:00:30Z");
        pod["metadata"]["annotations"] = json!({"micold.dev/worker-settings-hash": "abc"});
        (200, pod)
    }));
    let pod = adapter(&stub, &token).get(ObjectKind::Pod, "p").await;
    let pod = pod.unwrap().unwrap();
    assert_eq!(pod.created, 1_798_192_800);
    assert_eq!(pod.gone_by, Some(pod.created + 30));
    assert_eq!(pod.annotations["micold.dev/worker-settings-hash"], "abc");
}
