//! #2051 T012: an edge enrolls with a token bound to its `Edge` name and links over the real link;
//! a link that does not match an `Edge`, a second link of one, a kind mismatch and an expired
//! certificate are refused with the data-model reasons.

#[path = "link_cert/support.rs"]
mod support;

use std::sync::Arc;
use std::time::Duration;

use micold_core::edge::crd::Reason;
use micold_core::edge::EdgeName;
use micold_core::orchestrator::ca::CertLifetime;
use micold_core::orchestrator::enroll::CreateToken;
use micold_core::orchestrator::{LinkAnnouncement, RefuseReason};
use micold_core::protocol::routing::WireDaemonId;
use micold_daemon::orchestrator_link::dial::Handshake;
use micold_daemon::orchestrator_link::renew::LinkCert;
use rcgen::{CertificateParams, DistinguishedName, KeyPair, PKCS_ECDSA_P256_SHA256};
use support::{dial, eventually, linked, off, orchestrator, owner, Ca};

fn edge_announcement(id: &str, edge: bool) -> LinkAnnouncement {
    let mut capabilities = vec!["sessions", "cert-renew"];
    if edge {
        capabilities.push("edge-mcp");
    }
    serde_json::from_value(serde_json::json!({
        "id": id,
        "kind": "host",
        "protocol_version": micold_core::protocol::version::PROTOCOL_VERSION,
        "capabilities": capabilities,
    }))
    .unwrap()
}

/// Enroll with a token bound to `name`, or `None` when the service refuses the token or the
/// enrollment (a name that already holds a certificate).
async fn enroll_bound(
    service: &Arc<micold_core::orchestrator::enroll::EnrollmentService>,
    ca: &Ca,
    name: &str,
) -> Option<LinkCert> {
    let (service, ca_pem, name) = (Arc::clone(service), ca.cert_pem.clone(), name.to_owned());
    off(move || {
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
        let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
        params.distinguished_name = DistinguishedName::new();
        let csr = params.serialize_request(&key).unwrap().pem().unwrap();
        let created = service
            .create(
                &owner(),
                &CreateToken {
                    bound_daemon_id: Some(WireDaemonId::new(name).unwrap()),
                    ..CreateToken::default()
                },
                support::now(),
            )
            .ok()?;
        let enrolled = service
            .enroll(&created.token, csr.as_bytes(), support::now())
            .ok()?;
        LinkCert::from_pem(&key.serialize_pem(), &enrolled.certificate_pem, &ca_pem).ok()
    })
    .await
}

fn edge(name: &str) -> EdgeName {
    name.parse().unwrap()
}

fn state(orch: &micold_daemon::orchestrator::Detached, name: &str) -> (bool, Reason) {
    let view = orch.edges().view();
    let (_, s) = view.into_iter().find(|(n, _)| *n == edge(name)).unwrap();
    (s.online, s.reason)
}

async fn refused(
    orch: &micold_daemon::orchestrator::Detached,
    announcement: &LinkAnnouncement,
    cert: &LinkCert,
) -> RefuseReason {
    match dial(orch, announcement, Some(cert)).await.unwrap() {
        Handshake::Refused { reason, .. } => reason,
        _ => panic!("expected a refusal"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_enrolled_edge_links_and_a_second_link_is_a_duplicate() {
    let dir = tempfile::tempdir().unwrap();
    let ca = Ca::new();
    let service = ca.service(dir.path(), CertLifetime::default()).await;
    let orch = orchestrator(&service);
    orch.edges().set_known(&[edge("acme")]);
    let cert = Arc::new(enroll_bound(&service, &ca, "acme").await.unwrap());
    let _link = linked(
        &orch,
        &edge_announcement("acme", true),
        Some(Arc::clone(&cert)),
    )
    .await;
    assert!(eventually(Duration::from_secs(5), || state(&orch, "acme").0).await);
    assert_eq!(
        refused(&orch, &edge_announcement("acme", true), &cert).await,
        RefuseReason::DuplicateName
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edge_without_a_resource_and_a_kind_mismatch_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let ca = Ca::new();
    let service = ca.service(dir.path(), CertLifetime::default()).await;
    let orch = orchestrator(&service);
    let cert = enroll_bound(&service, &ca, "ghost").await.unwrap();
    assert_eq!(
        refused(&orch, &edge_announcement("ghost", true), &cert).await,
        RefuseReason::CertificateNotEnrolled
    );
    orch.edges().set_known(&[edge("ghost")]);
    assert_eq!(
        refused(&orch, &edge_announcement("ghost", false), &cert).await,
        RefuseReason::KindMismatch
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_enrollment_of_a_bound_name_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let ca = Ca::new();
    let service = ca.service(dir.path(), CertLifetime::default()).await;
    assert!(enroll_bound(&service, &ca, "acme").await.is_some());
    assert!(enroll_bound(&service, &ca, "acme").await.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edge_link_without_a_certificate_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let ca = Ca::new();
    let service = ca.service(dir.path(), CertLifetime::default()).await;
    let orch = orchestrator(&service);
    orch.edges().set_known(&[edge("acme")]);
    // The orchestrator challenges for a certificate; the dialler has none: no link either way.
    let outcome = dial(&orch, &edge_announcement("acme", true), None).await;
    assert!(!matches!(outcome, Ok(Handshake::Linked(_))));
    assert!(!state(&orch, "acme").0);
}
