//! #1729 M2, US3 (FR-013..FR-015, SC-003): two orchestrator replicas on one SQLite file; a revoke
//! on A closes the daemon's link on B within 5 s, and every later connect is refused as revoked.

#[path = "link_cert/support.rs"]
mod support;

use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::access::ca::CertLifetime;
use micold_core::fleet::announce::RefuseReason;
use micold_core::platform::protocol::routing::WireDaemonId;
use micold_daemon::fleet::orchestrator_link::dial::Handshake;
use support::{announcement, dial, enroll, linked, now, orchestrator, owner, Ca};

#[tokio::test(flavor = "multi_thread")]
async fn a_revoke_on_one_replica_closes_the_link_on_the_other_within_five_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let ca = Ca::new();
    let a = ca.service(dir.path(), CertLifetime::default()).await;
    let b = ca.service(dir.path(), CertLifetime::default()).await;
    let (id, cert, _) = enroll(&a, &ca).await;
    let cert = Arc::new(cert);
    let (replica_a, replica_b) = (orchestrator(&a), orchestrator(&b));
    let link = linked(
        &replica_b,
        &announcement(&id, true),
        Some(Arc::clone(&cert)),
    )
    .await;
    // Let B's first poll record where the store is.
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    assert!(!link.is_finished());

    let daemon = WireDaemonId::new(id.as_str()).unwrap();
    let revoked_at = Instant::now();
    let revoker = Arc::clone(&a);
    support::off(move || {
        revoker
            .revoke_daemon(&owner(), &daemon, "laptop stolen", now())
            .unwrap()
    })
    .await;
    tokio::time::timeout(Duration::from_secs(5), link)
        .await
        .expect("the link on B closes within 5 s")
        .unwrap()
        .ok();
    assert!(revoked_at.elapsed() < Duration::from_secs(5));

    for replica in [&replica_a, &replica_b] {
        match dial(replica, &announcement(&id, true), Some(&cert))
            .await
            .unwrap()
        {
            Handshake::Refused { reason, .. } => assert_eq!(reason, RefuseReason::Revoked),
            _ => panic!("a revoked daemon linked"),
        }
        // Without its certificate it is refused too.
        match dial(replica, &announcement(&id, false), None)
            .await
            .unwrap()
        {
            Handshake::Refused { reason, .. } => assert_eq!(reason, RefuseReason::Revoked),
            _ => panic!("a revoked daemon linked without its certificate"),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoke_on_the_same_replica_closes_the_link_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let ca = Ca::new();
    let service = ca.service(dir.path(), CertLifetime::default()).await;
    let (id, cert, _) = enroll(&service, &ca).await;
    let orch = orchestrator(&service);
    let link = linked(&orch, &announcement(&id, true), Some(Arc::new(cert))).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let daemon = WireDaemonId::new(id.as_str()).unwrap();
    let revoker = Arc::clone(&service);
    support::off(move || {
        revoker
            .revoke_daemon(&owner(), &daemon, "done", now())
            .unwrap()
    })
    .await;
    tokio::time::timeout(Duration::from_secs(1), link)
        .await
        .expect("closed at once")
        .unwrap()
        .ok();
}
