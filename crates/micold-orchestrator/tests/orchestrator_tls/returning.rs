//! #3064: a provisioned daemon that was off past its certificate's life. Its certificate is renewed
//! over the link alone, which refuses an expired one, so it enrolls again through the enrollment
//! listener with its own expired key, and then links under its old id. Nobody else does.

use std::net::SocketAddr;
use std::sync::Arc;

use micold_core::access::audit::{AuditStore, MemoryAuditStore};
use micold_core::access::auth::{MemoryAuthStore, UserId};
use micold_core::access::ca::CertLifetime;
use micold_core::access::enroll::{action, CreateToken, EnrollmentService};
use micold_core::fleet::dial::{LinkStatus, TlsFailure};
use micold_core::fleet::record::TenantId;
use micold_core::platform::daemon_config::{self, DaemonConfig};
use micold_core::platform::protocol::routing::WireDaemonId;
use micold_orchestrator::access::ca_files::CaMaterial;
use micold_orchestrator::access::enroll_http::{acceptor, serve, EnrollContext, ServerCert};
use micold_orchestrator::platform::shutdown::Shutdown;

use crate::support::{record_when, WITHIN};
use crate::tls_support::*;

const ID: &str = "alpha";
const DAY: u64 = 24 * 3600;

/// The CA's enrollment service with daemon [`ID`] enrolled ten days ago, and its listener.
struct Enrollment {
    service: Arc<EnrollmentService>,
    audit: MemoryAuditStore,
    owner: UserId,
    addr: SocketAddr,
    pair: Pair,
}

async fn enrollment(pki: &Pki, provisioned: bool) -> Enrollment {
    let tenant = TenantId::default();
    let audit = MemoryAuditStore::new(tenant.clone());
    let service = Arc::new(EnrollmentService::new(
        tenant.clone(),
        Arc::new(MemoryAuthStore::new(tenant)),
        Arc::new(audit.clone()),
        Arc::new(pki.ca()),
        CertLifetime::default(),
    ));
    let owner = UserId::new("owner").unwrap();
    let then = unix_now() - 10 * DAY;
    let bound = CreateToken {
        bound_daemon_id: Some(WireDaemonId::new(ID).unwrap()),
        ..CreateToken::default()
    };
    let token = service.create(&owner, &bound, then).unwrap().token;
    let key = rcgen::KeyPair::generate().unwrap();
    let csr = rcgen::CertificateParams::default()
        .serialize_request(&key)
        .unwrap();
    let enrolled = service
        .enroll(&token, csr.pem().unwrap().as_bytes(), then)
        .unwrap();
    let (cert, key) = pki.write(ID, &enrolled.certificate_pem, &key.serialize_pem());

    let server = pki.server("enroll");
    let material = CaMaterial {
        ca: pki.ca(),
        server_chain_pem: std::fs::read_to_string(&server.cert).unwrap(),
        server_key_pem: std::fs::read_to_string(&server.key).unwrap(),
    };
    let acceptor = acceptor(Arc::new(ServerCert::from_material(&material).unwrap())).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let ctx = EnrollContext::new(Arc::clone(&service), Arc::new(unix_now));
    let _ = ctx
        .returning
        .set(Arc::new(move |id: &str| provisioned && id == ID));
    tokio::spawn(serve(
        listener,
        acceptor,
        Arc::new(ctx),
        Shutdown::default(),
    ));
    Enrollment {
        service,
        audit,
        owner,
        addr,
        pair: Pair {
            cert,
            key,
            serial: String::new(),
        },
    }
}

/// The configuration a provisioned daemon has: where it links, and where it enrolls.
fn config(pki: &Pki, link: u16, enrollment: &Enrollment) -> Arc<DaemonConfig> {
    let text = format!(
        "schema = 1\n[daemon]\nname = \"{ID}\"\nid = \"{ID}\"\nkind = \"kubernetes\"\n\
         [orchestrator]\nurl = \"https://localhost:{link}\"\nca_file = \"{}\"\n\
         cert_file = \"{}\"\nkey_file = \"{}\"\nenroll_url = \"https://localhost:{}/v1/enroll\"\n",
        pki.ca_file.display(),
        enrollment.pair.cert.display(),
        enrollment.pair.key.display(),
        enrollment.addr.port(),
    );
    Arc::new(daemon_config::parse(&text, "daemon.toml").unwrap())
}

fn returns(enrollment: &Enrollment) -> usize {
    let rows = enrollment.audit.recent(50, None).unwrap();
    rows.iter()
        .filter(|row| row.action == action::DAEMON_REENROLLED)
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_provisioned_daemon_off_past_its_certificates_life_links_again() {
    let rig = crate::setup().await;
    let enrollment = enrollment(&rig.pki, true).await;
    let old = std::fs::read_to_string(&enrollment.pair.cert).unwrap();
    let daemon = TlsDaemon::start(&config(&rig.pki, rig.port, &enrollment));
    daemon.linked().await;
    record_when(&rig.orchestrator, ID, |r| r["health"] == "online").await;
    assert_eq!(returns(&enrollment), 1);
    assert_ne!(
        std::fs::read_to_string(&enrollment.pair.cert).unwrap(),
        old,
        "the new certificate is on disk, for the next restart"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_or_a_hand_added_daemon_stays_refused_after_its_expiry() {
    for (provisioned, revoked) in [(true, true), (false, false)] {
        let rig = crate::setup().await;
        let enrollment = enrollment(&rig.pki, provisioned).await;
        if revoked {
            let id = WireDaemonId::new(ID).unwrap();
            enrollment
                .service
                .revoke_daemon(&enrollment.owner, &id, "gone", unix_now())
                .unwrap();
        }
        let old = std::fs::read_to_string(&enrollment.pair.cert).unwrap();
        let daemon = TlsDaemon::start(&config(&rig.pki, rig.port, &enrollment));
        let status = daemon
            .status_when(WITHIN, |s| {
                matches!(s, LinkStatus::TlsFailed(_) | LinkStatus::Linked)
            })
            .await;
        assert_eq!(status, LinkStatus::TlsFailed(TlsFailure::Expired));
        assert_eq!(returns(&enrollment), 0);
        assert_eq!(std::fs::read_to_string(&enrollment.pair.cert).unwrap(), old);
    }
}
