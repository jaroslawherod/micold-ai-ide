//! A real enrollment endpoint on loopback for the enrollment tests (#1729): a CA and server
//! certificate in a temporary data directory, a service over the in-memory stores, the listener
//! serving, and a raw client that verifies the server against the CA.
#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use micold_core::access::audit::MemoryAuditStore;
use micold_core::access::auth::{MemoryAuthStore, UserId};
use micold_core::access::ca::{CertLifetime, CertificateAuthority};
use micold_core::access::enroll::{CreateToken, EnrollmentService};
use micold_core::fleet::record::TenantId;
use micold_daemon::fleet::carrier::tls_files::ring_provider;
use micold_orchestrator::access::ca_files::load_or_create;
use micold_orchestrator::access::enroll_http::{
    acceptor, serve, EnrollContext, ListenerSlot, ServerCert,
};
use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair, PKCS_ECDSA_P256_SHA256};
use rustls::pki_types::{CertificateDer, ServerName};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio_rustls::TlsConnector;

pub struct Rig {
    pub addr: SocketAddr,
    pub service: Arc<EnrollmentService>,
    pub ca_pem: String,
    pub ca_sha256: String,
    pub audit: MemoryAuditStore,
    pub owner: UserId,
    pub data: tempfile::TempDir,
    /// Triggered, the listener stops accepting (#1742: the drain); a deadline too long to fire.
    pub stop: micold_orchestrator::platform::shutdown::Shutdown,
    /// Where `/listener/v1` is attached; unset, those paths fall through to `404`.
    pub listener: ListenerSlot,
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

pub async fn rig() -> Rig {
    let data = tempfile::tempdir().unwrap();
    let material =
        load_or_create(data.path(), "127.0.0.1", CertLifetime::default(), now()).unwrap();
    let cert = Arc::new(ServerCert::from_material(&material).unwrap());
    let acceptor = acceptor(cert).unwrap();
    let (ca_pem, ca_sha256) = (
        material.ca.ca_certificate().to_owned(),
        material.ca.fingerprint().to_owned(),
    );
    let tenant = TenantId::default();
    let audit = MemoryAuditStore::new(tenant.clone());
    let service = Arc::new(EnrollmentService::new(
        tenant.clone(),
        Arc::new(MemoryAuthStore::new(tenant.clone())),
        Arc::new(audit.clone()),
        Arc::new(material.ca),
        CertLifetime::default(),
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut ctx = EnrollContext::new(Arc::clone(&service), Arc::new(now));
    let listener_slot = ListenerSlot::default();
    ctx.listener = Arc::clone(&listener_slot);
    let ctx = Arc::new(ctx);
    let stop = micold_orchestrator::platform::shutdown::Shutdown::with_deadline(
        std::time::Duration::from_secs(3600),
        || {},
    );
    tokio::spawn(serve(listener, acceptor, ctx, stop.clone()));
    Rig {
        addr,
        service,
        ca_pem,
        ca_sha256,
        audit,
        owner: UserId::new("owner").unwrap(),
        data,
        stop,
        listener: listener_slot,
    }
}

impl Rig {
    pub fn token(&self, request: CreateToken) -> String {
        self.service
            .create(&self.owner, &request, now())
            .unwrap()
            .token
    }

    /// One raw HTTP request over TLS verified against the CA: (status, body).
    pub async fn send(
        &self,
        path: &str,
        body: &[u8],
        claimed_length: Option<usize>,
    ) -> (u16, String) {
        self.request("POST", path, None, body, claimed_length).await
    }

    /// One raw `method` request, with an optional `Authorization` header: (status, body).
    pub async fn request(
        &self,
        method: &str,
        path: &str,
        authorization: Option<&str>,
        body: &[u8],
        claimed_length: Option<usize>,
    ) -> (u16, String) {
        let mut roots = rustls::RootCertStore::empty();
        let (_, pem) = x509_parser::pem::parse_x509_pem(self.ca_pem.as_bytes()).unwrap();
        roots.add(CertificateDer::from(pem.contents)).unwrap();
        let config = rustls::ClientConfig::builder_with_provider(ring_provider())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let tcp = tokio::net::TcpStream::connect(self.addr).await.unwrap();
        let name = ServerName::try_from("127.0.0.1").unwrap();
        let mut tls = TlsConnector::from(Arc::new(config))
            .connect(name, tcp)
            .await
            .unwrap();
        let auth = authorization.map_or(String::new(), |a| format!("Authorization: {a}\r\n"));
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: orch\r\nContent-Type: application/json\r\n\
             {auth}Content-Length: {}\r\nConnection: close\r\n\r\n",
            claimed_length.unwrap_or(body.len())
        );
        tls.write_all(head.as_bytes()).await.unwrap();
        let _ = tls.write_all(body).await;
        let mut reply = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(5), tls.read_to_end(&mut reply)).await;
        let text = String::from_utf8_lossy(&reply).into_owned();
        let status = text
            .split(' ')
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let body = text
            .split_once("\r\n\r\n")
            .map(|(_, b)| b.to_owned())
            .unwrap_or_default();
        (status, body)
    }

    pub async fn enroll(&self, token: &str, csr: &str) -> (u16, String) {
        let body = serde_json::json!({ "token": token, "csr_pem": csr }).to_string();
        self.send("/v1/enroll", body.as_bytes(), None).await
    }
}

pub fn csr(named: Option<&str>) -> String {
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
    let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
    params.distinguished_name = DistinguishedName::new();
    if let Some(name) = named {
        params.distinguished_name.push(DnType::CommonName, name);
    }
    params.serialize_request(&key).unwrap().pem().unwrap()
}
