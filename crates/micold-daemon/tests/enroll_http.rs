//! The enrollment endpoint over real TLS on loopback (#1729, contracts/enroll-http.md): the 200
//! shape, the 400/403/409 mapping, the 16 KiB body cap, the 429 failure limit, and a reply that
//! never echoes the token.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use micold_core::orchestrator::audit::MemoryAuditStore;
use micold_core::orchestrator::ca::{CertLifetime, CertificateAuthority};
use micold_core::orchestrator::enroll::{CreateToken, EnrollmentService};
use micold_core::orchestrator::{MemoryAuthStore, TenantId, UserId};
use micold_daemon::orchestrator::ca_files::load_or_create;
use micold_daemon::orchestrator::enroll_http::{
    acceptor, ring_provider, serve, EnrollContext, ServerCert, MAX_BODY,
};
use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair, PKCS_ECDSA_P256_SHA256};
use rustls::pki_types::{CertificateDer, ServerName};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio_rustls::TlsConnector;

struct Rig {
    addr: SocketAddr,
    service: Arc<EnrollmentService>,
    ca_pem: String,
    ca_sha256: String,
    owner: UserId,
    _data: tempfile::TempDir,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

async fn rig() -> Rig {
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
    let service = Arc::new(EnrollmentService::new(
        tenant.clone(),
        Arc::new(MemoryAuthStore::new(tenant.clone())),
        Arc::new(MemoryAuditStore::new(tenant)),
        Arc::new(material.ca),
        CertLifetime::default(),
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let ctx = Arc::new(EnrollContext::new(Arc::clone(&service), Arc::new(now)));
    tokio::spawn(serve(listener, acceptor, ctx));
    Rig {
        addr,
        service,
        ca_pem,
        ca_sha256,
        owner: UserId::new("owner").unwrap(),
        _data: data,
    }
}

impl Rig {
    fn token(&self, request: CreateToken) -> String {
        self.service
            .create(&self.owner, &request, now())
            .unwrap()
            .token
    }

    /// One raw HTTP request over TLS verified against the CA: (status, body).
    async fn send(&self, path: &str, body: &[u8], claimed_length: Option<usize>) -> (u16, String) {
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
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: orch\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n",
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

    async fn enroll(&self, token: &str, csr: &str) -> (u16, String) {
        let body = serde_json::json!({ "token": token, "csr_pem": csr }).to_string();
        self.send("/v1/enroll", body.as_bytes(), None).await
    }
}

fn csr(named: Option<&str>) -> String {
    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
    let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
    params.distinguished_name = DistinguishedName::new();
    if let Some(name) = named {
        params.distinguished_name.push(DnType::CommonName, name);
    }
    params.serialize_request(&key).unwrap().pem().unwrap()
}

fn error_of(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body).unwrap()["error"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn a_valid_token_and_csr_get_200_with_the_certificate_and_the_ca() {
    let rig = rig().await;
    let token = rig.token(CreateToken::default());
    let (status, body) = rig.enroll(&token, &csr(None)).await;
    assert_eq!(status, 200, "{body}");
    let reply: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(reply["daemon_id"].as_str().unwrap().starts_with("d-"));
    assert!(reply["certificate_pem"]
        .as_str()
        .unwrap()
        .contains("BEGIN CERTIFICATE"));
    assert_eq!(reply["ca_pem"].as_str().unwrap(), rig.ca_pem);
    assert_eq!(reply["ca_sha256"].as_str().unwrap(), rig.ca_sha256);
    assert!(reply["not_after"].as_u64().unwrap() > reply["not_before"].as_u64().unwrap());
    assert!(!body.contains(&token), "the reply never echoes the token");
    assert!(!body.contains("PRIVATE KEY"));
}

#[tokio::test]
async fn refusals_map_to_400_403_and_409_and_never_echo_the_token() {
    let rig = rig().await;
    let secret = "mce_ThisIsTheSecretValue";
    let spent = rig.token(CreateToken::default());
    assert_eq!(rig.enroll(&spent, &csr(None)).await.0, 200);
    let bound = rig.token(CreateToken {
        bound_daemon_id: Some(micold_core::protocol::routing::WireDaemonId::new("want").unwrap()),
        ..CreateToken::default()
    });
    let fresh = rig.token(CreateToken::default());
    let rsa = include_str!("../../micold-core/tests/fixtures/rsa2048.csr.pem");
    let cases: Vec<(String, String, u16, &str)> = vec![
        (secret.to_owned(), csr(None), 403, "unknown_token"),
        (spent.clone(), csr(None), 403, "token_spent"),
        (fresh.clone(), "not a csr".to_owned(), 400, "malformed_csr"),
        (fresh.clone(), rsa.to_owned(), 400, "unsupported_key"),
        (bound.clone(), csr(Some("other")), 409, "id_mismatch"),
    ];
    for (token, csr, expected_status, expected_error) in cases {
        let (status, body) = rig.enroll(&token, &csr).await;
        assert_eq!(
            (status, error_of(&body).as_str()),
            (expected_status, expected_error),
            "{body}"
        );
        assert!(
            !body.contains(&token),
            "{expected_error} echoed the token: {body}"
        );
    }
    assert_eq!(
        rig.enroll(&fresh, &csr(None)).await.0,
        200,
        "refused CSRs left the token unspent"
    );
}

#[tokio::test]
async fn other_paths_and_bad_json_are_refused() {
    let rig = rig().await;
    assert_eq!(rig.send("/v1/other", b"{}", None).await.0, 404);
    let (status, body) = rig.send("/v1/enroll", b"{not json", None).await;
    assert_eq!(
        (status, error_of(&body).as_str()),
        (400, "malformed_request")
    );
    let (status, body) = rig.send("/v1/enroll", br#"{"token":"x"}"#, None).await;
    assert_eq!(
        (status, error_of(&body).as_str()),
        (400, "malformed_request")
    );
}

#[tokio::test]
async fn a_body_over_16_kib_is_refused_413_and_exactly_16_kib_is_read() {
    let rig = rig().await;
    let (status, body) = rig
        .send("/v1/enroll", &vec![b'x'; MAX_BODY + 1], None)
        .await;
    assert_eq!((status, error_of(&body).as_str()), (413, "too_large"));
    // The claimed length alone is enough: the server does not wait for the body.
    let (status, _) = rig.send("/v1/enroll", b"", Some(MAX_BODY + 1)).await;
    assert_eq!(status, 413);
    let (status, body) = rig.send("/v1/enroll", &vec![b' '; MAX_BODY], None).await;
    assert_eq!(
        (status, error_of(&body).as_str()),
        (400, "malformed_request")
    );
}

#[tokio::test]
async fn the_eleventh_failure_from_one_address_in_a_minute_is_429() {
    let rig = rig().await;
    for attempt in 0..10 {
        let (status, _) = rig.enroll("mce_unknown", &csr(None)).await;
        assert_eq!(status, 403, "attempt {attempt}");
    }
    let (status, body) = rig.enroll("mce_unknown", &csr(None)).await;
    assert_eq!((status, error_of(&body).as_str()), (429, "rate_limited"));
    let good = rig.token(CreateToken::default());
    assert_eq!(
        rig.enroll(&good, &csr(None)).await.0,
        429,
        "the limit is per address"
    );
}
