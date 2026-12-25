//! #1729 M2, US2 (FR-011, SC-002): a daemon renews its certificate over the link without a
//! restart, two thirds into the lifetime, with a new serial for the same id; the files are
//! swapped and the link stays up across many renewals.

#[path = "link_cert/support.rs"]
mod support;

use std::sync::Arc;
use std::time::Duration;

use micold_core::access::ca::CertLifetime;
use micold_core::platform::protocol::routing::WireDaemonId;
use micold_daemon::fleet::orchestrator_link::renew::LinkCert;
use support::{announcement, enroll, eventually, linked, orchestrator, Ca};

/// Short enough that a renewal is due 4 s after issue.
fn short() -> CertLifetime {
    CertLifetime::unchecked_for_tests(Duration::from_secs(6))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_linked_daemon_renews_twice_and_keeps_its_link_and_id() {
    let dir = tempfile::tempdir().unwrap();
    let ca = Ca::new();
    let service = ca.service(dir.path(), short()).await;
    let (id, cert, key) = enroll(&service, &ca).await;
    // On disk, as `micold-daemon enroll` leaves it, so the swap is seen in the files.
    let files = tempfile::tempdir().unwrap();
    let (key_path, cert_path, ca_path) = (
        files.path().join("daemon.key"),
        files.path().join("daemon.crt"),
        files.path().join("ca.crt"),
    );
    std::fs::write(&key_path, key.serialize_pem()).unwrap();
    std::fs::write(&cert_path, cert.certificate_pem()).unwrap();
    std::fs::write(&ca_path, &ca.cert_pem).unwrap();
    let cert = Arc::new(LinkCert::load(&key_path, &cert_path, &ca_path).unwrap());
    let first = cert.certificate_pem();

    let orch = orchestrator(&service);
    let link = linked(&orch, &announcement(&id, true), Some(Arc::clone(&cert))).await;

    let mut seen = vec![first.clone()];
    for round in 0..2 {
        let renewed = eventually(Duration::from_secs(12), || {
            let now = cert.certificate_pem();
            if seen.contains(&now) {
                return false;
            }
            seen.push(now);
            true
        })
        .await;
        assert!(renewed, "renewal {round} did not happen");
        assert!(
            !link.is_finished(),
            "the link dropped during renewal {round}"
        );
    }
    let on_disk = std::fs::read_to_string(&cert_path).unwrap();
    assert_eq!(
        on_disk,
        cert.certificate_pem(),
        "the certificate file was swapped"
    );
    assert_ne!(
        std::fs::read_to_string(&key_path).unwrap(),
        key.serialize_pem()
    );
    let (svc, daemon) = (
        Arc::clone(&service),
        WireDaemonId::new(id.as_str()).unwrap(),
    );
    let row = support::off(move || svc.enrolled(&daemon).unwrap().unwrap()).await;
    assert_eq!(
        row.current_expires_at,
        cert.not_after(),
        "same id, newest serial recorded"
    );
    assert!(support::listed(&orch).await.contains(&id));
    link.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_past_due_renews_as_soon_as_it_links_again() {
    let dir = tempfile::tempdir().unwrap();
    let ca = Ca::new();
    let service = ca.service(dir.path(), short()).await;
    let (id, cert, _) = enroll(&service, &ca).await;
    let cert = Arc::new(cert);
    let first = cert.certificate_pem();
    // The orchestrator is down past the due time: nothing renews meanwhile.
    tokio::time::sleep(Duration::from_millis(4_500)).await;
    assert_eq!(cert.certificate_pem(), first);
    let orch = orchestrator(&service);
    let link = linked(&orch, &announcement(&id, true), Some(Arc::clone(&cert))).await;
    assert!(
        eventually(Duration::from_secs(3), || cert.certificate_pem() != first).await,
        "renewed right after linking"
    );
    assert!(!link.is_finished());
    link.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_renewal_backs_off_doubling_up_to_five_minutes() {
    let ca = Ca::new();
    let dir = tempfile::tempdir().unwrap();
    let service = ca.service(dir.path(), CertLifetime::default()).await;
    let (_, cert, _) = enroll(&service, &ca).await;
    let waits: Vec<u64> = (0..12).map(|_| cert.next_backoff().as_secs()).collect();
    assert_eq!(&waits[..4], &[1, 2, 4, 8]);
    assert_eq!(*waits.last().unwrap(), 300);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unenrolled_daemon_links_on_socket_trust_and_is_never_challenged() {
    let dir = tempfile::tempdir().unwrap();
    let ca = Ca::new();
    let service = ca.service(dir.path(), CertLifetime::default()).await;
    let orch = orchestrator(&service);
    let link = linked(&orch, &announcement("plain", false), None).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!link.is_finished());
    link.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_renewal_advances_the_backoff_once() {
    use futures_util::{SinkExt as _, StreamExt as _};
    use micold_core::platform::protocol::codec::{raw_frame_codec, ClientCodec};
    use micold_core::platform::protocol::messages::{ClientMsg, DaemonMsg};
    use micold_core::platform::protocol::routing::{control_body, control_payload};
    use tokio_util::codec::Framed;

    let dir = tempfile::tempdir().unwrap();
    let ca = Ca::new();
    let service = ca.service(dir.path(), short()).await;
    let cert = Arc::new(enroll(&service, &ca).await.1);
    let (near, far) = tokio::io::duplex(64 * 1024);
    let link = support::steady(
        Framed::new(near, ClientCodec::new()),
        Some(Arc::clone(&cert)),
    );
    let mut far = Framed::new(far, raw_frame_codec());
    let request = tokio::time::timeout(Duration::from_secs(10), far.next())
        .await
        .expect("a renewal request")
        .unwrap()
        .unwrap();
    let body = control_body(&request).unwrap();
    assert!(matches!(
        serde_json::from_slice(body),
        Ok(ClientMsg::RenewRequest { .. })
    ));
    // Sending the request is not a failure: the backoff has not moved.
    assert_eq!(cert.peek_backoff(), Duration::from_secs(1));
    let refusal = DaemonMsg::RenewRefused {
        error: "not_due".to_owned(),
    };
    far.send(bytes::Bytes::from(control_payload(&refusal).unwrap()))
        .await
        .unwrap();
    assert!(
        eventually(Duration::from_secs(3), || cert.peek_backoff()
            == Duration::from_secs(2))
        .await,
        "the refusal advances the backoff"
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(cert.peek_backoff(), Duration::from_secs(2));
    link.abort();
}
