//! The `Edge` controller against an in-memory API (#2051, T015): the status the registry implies
//! is written, `lastSeen` is throttled, and a foreign status is overwritten.

use std::sync::{Arc, Mutex};

use futures_util::future::{BoxFuture, FutureExt};
use micold_core::edge::crd::{EdgeStatus, Phase, Reason};
use micold_core::edge::EdgeName;
use micold_core::protocol::routing::WireDaemonId;
use micold_daemon::orchestrator::edge_controller::{
    parse_rfc3339, reconcile, EdgeApi, EdgeObject, LAST_SEEN_EVERY,
};
use micold_daemon::orchestrator::edge_registry::EdgeRegistry;

#[derive(Default)]
struct Fake {
    objects: Mutex<Vec<EdgeObject>>,
    writes: Mutex<usize>,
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
