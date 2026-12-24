//! The `Edge` controller against an in-memory API (#2051, T015): the status the registry implies
//! is written, `lastSeen` is throttled, and a foreign status is overwritten.

use std::sync::{Arc, Mutex};

use futures_util::future::{BoxFuture, FutureExt};
use micold_core::fleet::edge::crd::{EdgeStatus, Phase, Reason};
use micold_core::fleet::edge::EdgeName;
use micold_core::platform::protocol::routing::WireDaemonId;
use micold_orchestrator::fleet::edge_controller::{
    parse_rfc3339, reconcile, run, EdgeApi, EdgeObject, KubeEdges, FIELD_MANAGER, LAST_SEEN_EVERY,
};
use micold_orchestrator::fleet::edge_registry::EdgeRegistry;

#[derive(Default)]
struct Fake {
    objects: Mutex<Vec<EdgeObject>>,
    writes: Mutex<usize>,
    /// Every write fails.
    failing: bool,
}

impl Fake {
    fn with(names: &[&str]) -> Arc<Self> {
        let fake = Self::default();
        *fake.objects.lock().unwrap() = names
            .iter()
            .map(|n| EdgeObject {
                name: n.parse().unwrap(),
                generation: Some(1),
                status: None,
            })
            .collect();
        Arc::new(fake)
    }

    fn status(&self, name: &str) -> EdgeStatus {
        let name: EdgeName = name.parse().unwrap();
        let objects = self.objects.lock().unwrap();
        objects
            .iter()
            .find(|o| o.name == name)
            .and_then(|o| o.status.clone())
            .expect("a status was written")
    }

    fn writes(&self) -> usize {
        *self.writes.lock().unwrap()
    }
}

impl EdgeApi for Fake {
    fn list(&self) -> BoxFuture<'_, Result<Vec<EdgeObject>, String>> {
        async move { Ok(self.objects.lock().unwrap().clone()) }.boxed()
    }

    fn apply_status<'a>(
        &'a self,
        name: &'a EdgeName,
        status: &'a EdgeStatus,
    ) -> BoxFuture<'a, Result<(), String>> {
        async move {
            *self.writes.lock().unwrap() += 1;
            if self.failing {
                return Err("forbidden".to_owned());
            }
            for o in self.objects.lock().unwrap().iter_mut() {
                if o.name == *name {
                    o.status = Some(status.clone());
                }
            }
            Ok(())
        }
        .boxed()
    }
}

fn id(name: &str) -> WireDaemonId {
    WireDaemonId::new(name).unwrap()
}

const T0: u64 = 1_781_000_000;

#[tokio::test]
async fn a_new_edge_is_offline_never_connected() {
    let (api, registry) = (Fake::with(&["acme"]), Arc::new(EdgeRegistry::default()));
    assert_eq!(reconcile(api.as_ref(), &registry).await, Ok(1));
    let status = api.status("acme");
    assert_eq!(status.phase, Phase::Offline);
    assert_eq!(status.reason, Some(Reason::NeverConnected));
    assert_eq!(status.observed_generation, Some(1));
    assert_eq!(reconcile(api.as_ref(), &registry).await, Ok(0), "settled");
}

#[tokio::test]
async fn a_link_makes_it_online_and_closing_it_makes_it_offline() {
    let (api, registry) = (Fake::with(&["acme"]), Arc::new(EdgeRegistry::default()));
    reconcile(api.as_ref(), &registry).await.unwrap();
    let guard = registry.link_up(&id("acme"), T0).expect("edge is known");
    reconcile(api.as_ref(), &registry).await.unwrap();
    let status = api.status("acme");
    assert_eq!(status.phase, Phase::Online);
    assert_eq!(status.reason, None);
    assert_eq!(
        status.last_seen.as_deref().and_then(parse_rfc3339),
        Some(T0)
    );

    drop(guard);
    reconcile(api.as_ref(), &registry).await.unwrap();
    let status = api.status("acme");
    assert_eq!(status.phase, Phase::Offline);
    assert_eq!(status.reason, Some(Reason::LinkClosed));
}

#[tokio::test]
async fn an_expired_certificate_is_the_reason_shown() {
    let (api, registry) = (Fake::with(&["acme"]), Arc::new(EdgeRegistry::default()));
    reconcile(api.as_ref(), &registry).await.unwrap();
    let guard = registry.link_up(&id("acme"), T0).unwrap();
    guard.closing_because(Reason::CertificateExpired);
    drop(guard);
    reconcile(api.as_ref(), &registry).await.unwrap();
    assert_eq!(api.status("acme").reason, Some(Reason::CertificateExpired));
}

#[tokio::test]
async fn last_seen_is_written_at_most_every_fifteen_seconds() {
    let (api, registry) = (Fake::with(&["acme"]), Arc::new(EdgeRegistry::default()));
    reconcile(api.as_ref(), &registry).await.unwrap();
    let guard = registry.link_up(&id("acme"), T0).unwrap();
    reconcile(api.as_ref(), &registry).await.unwrap();
    let before = api.writes();
    guard.seen(T0 + LAST_SEEN_EVERY - 1);
    assert_eq!(reconcile(api.as_ref(), &registry).await, Ok(0));
    guard.seen(T0 + LAST_SEEN_EVERY);
    assert_eq!(reconcile(api.as_ref(), &registry).await, Ok(1));
    assert_eq!(api.writes(), before + 1);
}

#[tokio::test]
async fn a_foreign_status_is_overwritten() {
    let (api, registry) = (Fake::with(&["acme"]), Arc::new(EdgeRegistry::default()));
    api.objects.lock().unwrap()[0].status = Some(EdgeStatus {
        phase: Phase::Online,
        last_seen: None,
        reason: None,
        observed_generation: Some(1),
    });
    assert_eq!(reconcile(api.as_ref(), &registry).await, Ok(1));
    assert_eq!(api.status("acme").phase, Phase::Offline);
}

#[test]
fn an_out_of_range_timestamp_is_not_parsed() {
    for bad in [
        "2026-13-01T00:00:00Z",
        "2026-00-01T00:00:00Z",
        "2026-01-32T00:00:00Z",
        "2026-01-01T24:00:00Z",
    ] {
        assert_eq!(parse_rfc3339(bad), None, "{bad}");
    }
}

#[tokio::test]
async fn a_status_without_last_seen_is_rewritten_once_the_edge_has_been_seen() {
    let (api, registry) = (Fake::with(&["acme"]), Arc::new(EdgeRegistry::default()));
    reconcile(api.as_ref(), &registry).await.unwrap();
    let _guard = registry.link_up(&id("acme"), T0).unwrap();
    // The stored status is online but has no `lastSeen`: stale against one that has.
    api.objects.lock().unwrap()[0].status = Some(EdgeStatus {
        phase: Phase::Online,
        last_seen: None,
        reason: None,
        observed_generation: Some(1),
    });
    assert_eq!(reconcile(api.as_ref(), &registry).await, Ok(1));
    assert!(api.status("acme").last_seen.is_some());
}

#[tokio::test]
async fn a_failed_status_write_is_not_counted_and_does_not_fail_the_pass() {
    let fake = Fake {
        failing: true,
        ..Fake::default()
    };
    *fake.objects.lock().unwrap() = Fake::with(&["acme"]).objects.lock().unwrap().clone();
    let registry = Arc::new(EdgeRegistry::default());
    assert_eq!(reconcile(&fake, &registry).await, Ok(0));
    assert_eq!(fake.writes(), 1, "the write was attempted");
}

#[tokio::test(start_paused = true)]
async fn run_writes_the_status_and_rewrites_it_when_the_registry_changes() {
    let (api, registry) = (Fake::with(&["acme"]), Arc::new(EdgeRegistry::default()));
    let task = tokio::spawn(run(api.clone(), Arc::clone(&registry)));
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(api.status("acme").phase, Phase::Offline);

    let guard = registry.link_up(&id("acme"), T0).unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    assert_eq!(api.status("acme").phase, Phase::Online);

    drop(guard);
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    assert_eq!(api.status("acme").reason, Some(Reason::LinkClosed));

    // Nothing changed: the periodic resync writes nothing more.
    let writes = api.writes();
    tokio::time::sleep(std::time::Duration::from_secs(11)).await;
    assert_eq!(api.writes(), writes);
    task.abort();
}

/// What `KubeEdges` sent: method, path and query, content type, body.
type Seen = Arc<Mutex<Vec<(String, String, Option<String>, String)>>>;

fn kube_edges(status: u16, reply: serde_json::Value) -> (KubeEdges, Seen) {
    let seen: Seen = Seen::default();
    let log = Arc::clone(&seen);
    let service = tower::service_fn(move |request: http::Request<kube::client::Body>| {
        let (log, reply) = (Arc::clone(&log), reply.clone());
        async move {
            let (parts, body) = request.into_parts();
            let body = body.collect_bytes().await.unwrap();
            log.lock().unwrap().push((
                parts.method.to_string(),
                parts.uri.to_string(),
                parts
                    .headers
                    .get("content-type")
                    .map(|v| v.to_str().unwrap().to_owned()),
                String::from_utf8(body.to_vec()).unwrap(),
            ));
            Ok::<_, std::convert::Infallible>(
                http::Response::builder()
                    .status(status)
                    .header("content-type", "application/json")
                    .body(kube::client::Body::from(reply.to_string().into_bytes()))
                    .unwrap(),
            )
        }
    });
    let client = kube::Client::new(service, "default");
    (KubeEdges::with_client(client, "micold"), seen)
}

fn edge_json(name: &str, status: Option<serde_json::Value>) -> serde_json::Value {
    let mut object = serde_json::json!({
        "apiVersion": "micold.dev/v1",
        "kind": "Edge",
        "metadata": {"name": name, "generation": 3},
    });
    if let Some(status) = status {
        object["status"] = status;
    }
    object
}

#[tokio::test]
async fn kube_list_reads_names_generation_and_status_and_skips_invalid_names() {
    let items = serde_json::json!({
        "apiVersion": "micold.dev/v1",
        "kind": "EdgeList",
        "metadata": {},
        "items": [
            edge_json("acme", Some(serde_json::json!({
                "phase": "Online",
                "lastSeen": "2026-06-09T10:13:20Z",
                "observedGeneration": 3
            }))),
            edge_json("beta", None),
            edge_json("Not_A_Name", None),
        ],
    });
    let (edges, seen) = kube_edges(200, items);
    let listed = edges.list().await.unwrap();
    let names: Vec<&str> = listed.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["acme", "beta"]);
    assert_eq!(listed[0].generation, Some(3));
    let status = listed[0].status.as_ref().expect("status parsed");
    assert_eq!(status.phase, Phase::Online);
    assert_eq!(status.last_seen.as_deref(), Some("2026-06-09T10:13:20Z"));
    assert!(listed[1].status.is_none());
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].0, "GET");
    assert!(
        seen[0].1.contains(&format!(
            "/apis/{}/{}/namespaces/micold/{}",
            micold_core::fleet::edge::crd::GROUP,
            micold_core::fleet::edge::crd::VERSION,
            micold_core::fleet::edge::crd::PLURAL
        )),
        "{}",
        seen[0].1
    );
}

#[tokio::test]
async fn kube_list_failure_is_an_error_string() {
    let failure = serde_json::json!({
        "kind": "Status", "apiVersion": "v1", "metadata": {}, "status": "Failure",
        "message": "boom", "reason": "InternalError", "code": 500
    });
    let (edges, _) = kube_edges(500, failure);
    assert!(edges.list().await.unwrap_err().contains("boom"));
}

#[tokio::test]
async fn kube_apply_status_patches_the_status_subresource_as_the_field_manager() {
    let (edges, seen) = kube_edges(200, edge_json("acme", None));
    let status = EdgeStatus {
        phase: Phase::Offline,
        last_seen: None,
        reason: Some(Reason::NeverConnected),
        observed_generation: Some(3),
    };
    edges
        .apply_status(&"acme".parse().unwrap(), &status)
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    let (method, uri, content_type, body) = &seen[0];
    assert_eq!(method, "PATCH");
    let path = format!(
        "/apis/{}/{}/namespaces/micold/{}/acme/status",
        micold_core::fleet::edge::crd::GROUP,
        micold_core::fleet::edge::crd::VERSION,
        micold_core::fleet::edge::crd::PLURAL
    );
    assert!(uri.contains(&path), "{uri}");
    assert!(
        uri.contains(&format!("fieldManager={FIELD_MANAGER}")),
        "{uri}"
    );
    assert!(uri.contains("force=true"), "{uri}");
    assert_eq!(
        content_type.as_deref(),
        Some("application/apply-patch+yaml")
    );
    let body: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(body["status"]["phase"], "Offline");
    assert_eq!(body["status"]["reason"], "NeverConnected");
    assert_eq!(body["kind"], "Edge");
}

#[tokio::test]
async fn kube_apply_status_failure_is_an_error_string() {
    let failure = serde_json::json!({
        "kind": "Status", "apiVersion": "v1", "metadata": {}, "status": "Failure",
        "message": "forbidden by policy", "reason": "Forbidden", "code": 403
    });
    let (edges, _) = kube_edges(403, failure);
    let status = EdgeStatus {
        phase: Phase::Offline,
        last_seen: None,
        reason: None,
        observed_generation: None,
    };
    let error = edges
        .apply_status(&"acme".parse().unwrap(), &status)
        .await
        .unwrap_err();
    assert!(error.contains("forbidden by policy"), "{error}");
}
