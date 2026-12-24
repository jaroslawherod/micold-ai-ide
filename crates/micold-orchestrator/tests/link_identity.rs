//! #1729 M2, US4 (FR-016, FR-017, SC-006): the certificate decides a link's identity. A daemon
//! enrolled as `d1` that announces `d2` links as `d1`, logged and audited; a daemon refuses an
//! orchestrator, or a renewed certificate, of another CA; an enrolled id without its certificate
//! is refused.

#[path = "link_cert/support.rs"]
mod support;

use std::sync::Arc;
use std::time::Duration;

use micold_core::access::ca::CertLifetime;
use micold_core::access::enroll::action;
use micold_core::fleet::announce::RefuseReason;
use micold_daemon::fleet::orchestrator_link::dial::Handshake;
use micold_daemon::fleet::orchestrator_link::renew::LinkCert;
use support::{announcement, dial, enroll, linked, listed, orchestrator, Ca};

#[tokio::test(flavor = "multi_thread")]
async fn an_announced_id_other_than_the_certificates_is_ignored_and_audited() {
    let dir = tempfile::tempdir().unwrap();
    let ca = Ca::new();
    let service = ca.service(dir.path(), CertLifetime::default()).await;
    let (d1, cert, _) = enroll(&service, &ca).await;
    let orch = orchestrator(&service);
    let link = linked(&orch, &announcement("d2", true), Some(Arc::new(cert))).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let ids = listed(&orch).await;
    assert!(ids.contains(&d1), "{ids:?}");
    assert!(!ids.contains(&"d2".to_owned()), "{ids:?}");
    let path = dir.path().to_path_buf();
    let rows = support::off(move || {
        use micold_core::access::audit::AuditStore as _;
        let handle = micold_orchestrator::platform::store::StoreHandle::open_sqlite(&path).unwrap();
        micold_orchestrator::access::audit_store::SqlAuditStore::new(
            handle,
            micold_core::fleet::record::TenantId::new(None),
        )
        .recent(20, None)
        .unwrap()
    })
    .await;
    assert!(
        rows.iter().any(|r| r.action == action::IDENTITY_MISMATCH
            && r.target == d1
            && r.detail.contains("d2")),
        "{rows:?}"
    );
    link.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_refuses_an_orchestrator_of_another_ca() {
    let dir = tempfile::tempdir().unwrap();
    let ours = Ca::new();
    let theirs = Ca::new();
    let our_service = ours.service(dir.path(), CertLifetime::default()).await;
    let (id, cert, _) = enroll(&our_service, &ours).await;
    let other_dir = tempfile::tempdir().unwrap();
    let impostor = orchestrator(
        &theirs
            .service(other_dir.path(), CertLifetime::default())
            .await,
    );
    let attempt = dial(&impostor, &announcement(&id, true), Some(&cert)).await;
    assert!(attempt.is_err(), "linked to an orchestrator of another CA");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_refuses_a_renewed_certificate_of_another_ca() {
    let dir = tempfile::tempdir().unwrap();
    let ours = Ca::new();
    let theirs = Ca::new();
    let ours_service = ours.service(dir.path(), CertLifetime::default()).await;
    let (_, cert, _) = enroll(&ours_service, &ours).await;
    let other_dir = tempfile::tempdir().unwrap();
    let foreign_service = theirs
        .service(other_dir.path(), CertLifetime::default())
        .await;
    let (_, foreign, foreign_key) = enroll(&foreign_service, &theirs).await;
    let before = cert.certificate_pem();
    assert!(cert
        .accept(&foreign_key, &foreign.certificate_pem())
        .is_err());
    assert_eq!(cert.certificate_pem(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_certificate_of_another_ca_or_an_enrolled_id_without_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let ours = Ca::new();
    let service = ours.service(dir.path(), CertLifetime::default()).await;
    let (id, _, _) = enroll(&service, &ours).await;
    let orch = orchestrator(&service);
    // The enrolled id, on socket trust only.
    match dial(&orch, &announcement(&id, false), None).await.unwrap() {
        Handshake::Refused { reason, .. } => assert_eq!(reason, RefuseReason::BadCertificate),
        _ => panic!("an enrolled id linked without its certificate"),
    }
    // A certificate of another CA, pinned to ours so the daemon side answers the challenge.
    let theirs = Ca::new();
    let other_dir = tempfile::tempdir().unwrap();
    let theirs_service = theirs
        .service(other_dir.path(), CertLifetime::default())
        .await;
    let (_, foreign, foreign_key) = enroll(&theirs_service, &theirs).await;
    let forged = LinkCert::from_pem(
        &foreign_key.serialize_pem(),
        &foreign.certificate_pem(),
        &ours.cert_pem,
    )
    .unwrap();
    match dial(&orch, &announcement(&id, true), Some(&forged))
        .await
        .unwrap()
    {
        Handshake::Refused { reason, .. } => assert_eq!(reason, RefuseReason::BadCertificate),
        _ => panic!("a certificate of another CA linked"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_refusal_before_any_challenge_is_a_refusal_not_an_error() {
    use futures_util::{SinkExt as _, StreamExt as _};
    use micold_core::fleet::announce::{LinkVerdict, MAX_PREAMBLE_FRAME};
    use tokio_util::codec::{Framed, LengthDelimitedCodec};

    let dir = tempfile::tempdir().unwrap();
    let ca = Ca::new();
    let service = ca.service(dir.path(), CertLifetime::default()).await;
    let (id, cert, _) = enroll(&service, &ca).await;
    let (near, far) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move {
        let codec = LengthDelimitedCodec::builder()
            .length_field_type::<u32>()
            .little_endian()
            .max_frame_length(MAX_PREAMBLE_FRAME)
            .new_codec();
        let mut far = Framed::new(far, codec);
        far.next().await.unwrap().unwrap();
        let verdict = LinkVerdict::Refused {
            reason: RefuseReason::VersionMismatch,
            orchestrator_version: 2,
            daemon_version: 1,
            message: "version mismatch".to_owned(),
        };
        far.send(bytes::Bytes::from(serde_json::to_vec(&verdict).unwrap()))
            .await
            .unwrap();
    });
    let outcome = micold_daemon::fleet::orchestrator_link::dial::attempt_with(
        near,
        &announcement(&id, true),
        Some(&cert),
    )
    .await
    .unwrap();
    match outcome {
        Handshake::Refused { reason, .. } => assert_eq!(reason, RefuseReason::VersionMismatch),
        _ => panic!("expected a refusal"),
    }
}
