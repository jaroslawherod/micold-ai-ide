//! What the #1729 M2 link tests share: a CA on a SQLite file, orchestrator replicas over it driven
//! through `Detached` on in-memory streams, and enrolled daemons holding a `LinkCert`.

#![allow(dead_code)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use micold_core::orchestrator::ca::{BuiltinCa, CertLifetime, CertificateAuthority as _};
use micold_core::orchestrator::enroll::{CreateToken, EnrollmentService};
use micold_core::orchestrator::{
    LinkAnnouncement, MemoryRegistryStore, TenantId, UserId, MAX_PREAMBLE_FRAME,
};
use micold_core::protocol::codec::ClientCodec;
use micold_core::protocol::routing::WireDaemonId;
use micold_core::protocol::version::PROTOCOL_VERSION;
use micold_daemon::orchestrator::db::{SqlAuditStore, SqlAuthStore, StoreHandle};
use micold_daemon::orchestrator::{Detached, SystemClock};
use micold_daemon::orchestrator_link::dial::{self, Handshake};
use micold_daemon::orchestrator_link::renew::LinkCert;
use rcgen::{CertificateParams, DistinguishedName, KeyPair, PKCS_ECDSA_P256_SHA256};
use tokio::io::DuplexStream;
use tokio::task::JoinHandle;
use tokio_util::codec::{Framed, LengthDelimitedCodec};

/// One CA, kept as PEM so every replica loads the same one.
pub struct Ca {
    pub cert_pem: String,
    pub key_pem: String,
}

impl Ca {
    pub fn new() -> Self {
        let (ca, key) = BuiltinCa::generate(now()).unwrap();
        Self {
            cert_pem: ca.ca_certificate().to_owned(),
            key_pem: BuiltinCa::key_pem(&key),
        }
    }

    /// A service of this CA over the SQLite file in `dir` (each call opens it again: a replica).
    pub async fn service(&self, dir: &Path, lifetime: CertLifetime) -> Arc<EnrollmentService> {
        let dir = dir.to_path_buf();
        let handle = off(move || StoreHandle::open_sqlite(&dir).unwrap()).await;
        let tenant = TenantId::new(None);
        let ca = BuiltinCa::load(&self.cert_pem, &self.key_pem).unwrap();
        assert!(!ca.fingerprint().is_empty());
        Arc::new(EnrollmentService::new(
            tenant.clone(),
            Arc::new(SqlAuthStore::new(Arc::clone(&handle), tenant.clone())),
            Arc::new(SqlAuditStore::new(handle, tenant)),
            Arc::new(ca),
            lifetime,
        ))
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

pub fn owner() -> UserId {
    UserId::new("owner").unwrap()
}

/// An orchestrator replica with `service`.
pub fn orchestrator(service: &Arc<EnrollmentService>) -> Detached {
    Detached::new(
        Arc::new(SystemClock),
        Arc::new(MemoryRegistryStore::default()),
    )
    .unwrap()
    .with_enrollment(Arc::clone(service))
}

/// Run a store call off the runtime: the SQL store refuses async callers.
pub async fn off<T: Send + 'static>(call: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(call).await.unwrap()
}

/// A daemon enrolled through `service` with a token: its id and its certificate.
pub async fn enroll(service: &Arc<EnrollmentService>, ca: &Ca) -> (String, LinkCert, KeyPair) {
    let (service, ca_pem) = (Arc::clone(service), ca.cert_pem.clone());
    off(move || enroll_now(&service, &ca_pem)).await
}

fn enroll_now(service: &EnrollmentService, ca_pem: &str) -> (String, LinkCert, KeyPair) {
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
    let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
    params.distinguished_name = DistinguishedName::new();
    let csr = params.serialize_request(&key).unwrap().pem().unwrap();
    let created = service
        .create(&owner(), &CreateToken::default(), now())
        .unwrap();
    let enrolled = service
        .enroll(&created.token, csr.as_bytes(), now())
        .unwrap();
    let cert = LinkCert::from_pem(&key.serialize_pem(), &enrolled.certificate_pem, ca_pem).unwrap();
    (enrolled.daemon_id.as_str().to_owned(), cert, key)
}

/// What a daemon `id` announces; with `cert-renew` when `certified`.
pub fn announcement(id: &str, certified: bool) -> LinkAnnouncement {
    let mut capabilities = vec!["sessions"];
    if certified {
        capabilities.push("cert-renew");
    }
    serde_json::from_value(serde_json::json!({
        "id": id,
        "kind": "host",
        "protocol_version": PROTOCOL_VERSION,
        "capabilities": capabilities,
    }))
    .unwrap()
}

/// Dial `orchestrator` over a fresh in-memory stream.
pub async fn dial(
    orchestrator: &Detached,
    announcement: &LinkAnnouncement,
    cert: Option<&LinkCert>,
) -> std::io::Result<Handshake<DuplexStream>> {
    let (near, far) = tokio::io::duplex(256 * 1024);
    tokio::spawn(orchestrator.serve(far));
    dial::attempt_with(near, announcement, cert).await
}

/// The steady state of a linked daemon, renewing `cert`, on its own task.
pub fn steady(
    framed: Framed<DuplexStream, ClientCodec>,
    cert: Option<Arc<LinkCert>>,
) -> JoinHandle<std::io::Result<()>> {
    tokio::spawn(dial::steady_with(framed, None, cert))
}

/// Link, expecting `Welcome`.
pub async fn linked(
    orchestrator: &Detached,
    announcement: &LinkAnnouncement,
    cert: Option<Arc<LinkCert>>,
) -> JoinHandle<std::io::Result<()>> {
    match dial(orchestrator, announcement, cert.as_deref())
        .await
        .unwrap()
    {
        Handshake::Linked(framed) => steady(framed, cert),
        Handshake::Refused { message, .. } => panic!("refused: {message}"),
        Handshake::HelloRefused(why) => panic!("Hello refused: {why}"),
    }
}

/// The ids in the orchestrator's listing.
pub async fn listed(orchestrator: &Detached) -> Vec<String> {
    let (near, far) = tokio::io::duplex(256 * 1024);
    tokio::spawn(orchestrator.serve(far));
    let codec = LengthDelimitedCodec::builder()
        .length_field_type::<u32>()
        .little_endian()
        .max_frame_length(MAX_PREAMBLE_FRAME)
        .new_codec();
    let mut framed = Framed::new(near, codec);
    framed
        .send(bytes::Bytes::from_static(br#"{"query":"list"}"#))
        .await
        .unwrap();
    let reply = framed.next().await.unwrap().unwrap();
    let value: serde_json::Value = serde_json::from_slice(&reply).unwrap();
    let mut ids = Vec::new();
    collect_ids(&value, &mut ids);
    ids
}

fn collect_ids(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::String(id)) = map.get("id") {
                out.push(id.clone());
            }
            map.values().for_each(|v| collect_ids(v, out));
        }
        serde_json::Value::Array(items) => items.iter().for_each(|v| collect_ids(v, out)),
        _ => {}
    }
}

/// Wait up to `limit` for `check`, polling every 50 ms.
pub async fn eventually(limit: Duration, mut check: impl FnMut() -> bool) -> bool {
    let end = tokio::time::Instant::now() + limit;
    while tokio::time::Instant::now() < end {
        if check() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    check()
}

/// What an edge (with `edge-mcp` when `edge`) or a plain daemon announces as `id`.
pub fn edge_announcement(id: &str, edge: bool) -> LinkAnnouncement {
    let mut capabilities = vec!["sessions", "cert-renew"];
    if edge {
        capabilities.push("edge-mcp");
    }
    serde_json::from_value(serde_json::json!({
        "id": id,
        "kind": "host",
        "protocol_version": PROTOCOL_VERSION,
        "capabilities": capabilities,
    }))
    .unwrap()
}

/// Enroll with a token bound to `name`, or `None` when the service refuses the token or the
/// enrollment (a name that already holds a certificate).
pub async fn enroll_bound(
    service: &Arc<EnrollmentService>,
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
                now(),
            )
            .ok()?;
        let enrolled = service.enroll(&created.token, csr.as_bytes(), now()).ok()?;
        LinkCert::from_pem(&key.serialize_pem(), &enrolled.certificate_pem, &ca_pem).ok()
    })
    .await
}
