//! The enrollment endpoint (#1729, FR-010, contracts/enroll-http.md): `POST /v1/enroll` over TLS on
//! its own listener. The server certificate is issued by the orchestrator CA; there is no client
//! certificate, because the daemon has none yet. Hand-written HTTP/1.1, one request per
//! connection, `Connection: close`, a 16 KiB body cap.
//!
//! A reply never echoes the token: an error carries one refusal name, a success the certificate
//! and the CA's public certificate. 10 failed requests from one address in a minute are answered
//! 429 until the oldest ages out.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use micold_core::orchestrator::ca::{CertLifetime, CertificateAuthority};
use micold_core::orchestrator::enroll::{Endpoints, EnrollError, EnrollRefusal, EnrollmentService};
use micold_core::orchestrator::TenantId;
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;

use super::ca_files::{load_or_create, CaMaterial};
use super::db::{SqlAuditStore, SqlAuthStore, StoreHandle};

/// The longest request body accepted.
pub const MAX_BODY: usize = 16 * 1024;
/// Failed requests one address may make per [`FAILURE_WINDOW`] before it is answered 429.
pub const MAX_FAILURES: usize = 10;
/// The window of [`MAX_FAILURES`].
pub const FAILURE_WINDOW: Duration = Duration::from_secs(60);
/// The longest request head read.
const MAX_HEAD: usize = 8 * 1024;
/// How long a peer may take for the TLS handshake and for the whole request.
const IO_TIMEOUT: Duration = Duration::from_secs(10);
/// How often the server certificate is checked for renewal (it is reissued in the last third of
/// its lifetime).
const REFRESH_EVERY: Duration = Duration::from_secs(600);

#[derive(Deserialize)]
struct EnrollRequest {
    token: String,
    csr_pem: String,
}

#[derive(Serialize)]
struct EnrollReply<'a> {
    daemon_id: &'a str,
    certificate_pem: &'a str,
    ca_pem: &'a str,
    ca_sha256: &'a str,
    not_before: u64,
    not_after: u64,
}

#[derive(Serialize)]
struct ErrorReply<'a> {
    error: &'a str,
}

/// Source addresses and when they failed.
#[derive(Default)]
struct FailureLimiter {
    failures: Mutex<HashMap<IpAddr, VecDeque<Instant>>>,
}

impl FailureLimiter {
    fn prune(queue: &mut VecDeque<Instant>, now: Instant) {
        while queue
            .front()
            .is_some_and(|at| now.duration_since(*at) >= FAILURE_WINDOW)
        {
            queue.pop_front();
        }
    }

    fn blocked(&self, ip: IpAddr) -> bool {
        let now = Instant::now();
        let mut all = self.failures.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(queue) = all.get_mut(&ip) else {
            return false;
        };
        Self::prune(queue, now);
        if queue.is_empty() {
            all.remove(&ip);
            return false;
        }
        queue.len() >= MAX_FAILURES
    }

    fn record(&self, ip: IpAddr) {
        let now = Instant::now();
        let mut all = self.failures.lock().unwrap_or_else(PoisonError::into_inner);
        let queue = all.entry(ip).or_default();
        Self::prune(queue, now);
        queue.push_back(now);
    }
}

/// What a request handler needs.
pub struct EnrollContext {
    /// The service that checks tokens and signs.
    pub service: Arc<EnrollmentService>,
    /// Unix seconds now.
    pub clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    limiter: FailureLimiter,
}

impl EnrollContext {
    /// A context over `service`, reading time from `clock`.
    pub fn new(service: Arc<EnrollmentService>, clock: Arc<dyn Fn() -> u64 + Send + Sync>) -> Self {
        Self {
            service,
            clock,
            limiter: FailureLimiter::default(),
        }
    }
}

/// The server certificate the listener presents, swapped when it is reissued.
#[derive(Debug)]
pub struct ServerCert {
    key: RwLock<Arc<CertifiedKey>>,
}

impl ServerCert {
    /// The certificate chain and key `material` holds.
    pub fn from_material(material: &CaMaterial) -> io::Result<Self> {
        Ok(Self {
            key: RwLock::new(certified_key(
                &material.server_chain_pem,
                &material.server_key_pem,
            )?),
        })
    }

    /// Present `material`'s certificate from now on.
    pub fn replace(&self, material: &CaMaterial) -> io::Result<()> {
        let key = certified_key(&material.server_chain_pem, &material.server_key_pem)?;
        *self.key.write().unwrap_or_else(PoisonError::into_inner) = key;
        Ok(())
    }
}

impl ResolvesServerCert for ServerCert {
    fn resolve(&self, _hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(Arc::clone(
            &self.key.read().unwrap_or_else(PoisonError::into_inner),
        ))
    }
}

fn certified_key(chain_pem: &str, key_pem: &str) -> io::Result<Arc<CertifiedKey>> {
    crate::carrier::tls_files::certified_key(chain_pem, key_pem, "server")
}

/// The ring crypto provider, TLS 1.2 and 1.3. rustls 0.23.48 deprecates `default_provider` for its
/// lack of post-quantum key exchange, which the private-CA enrollment link does not need and the
/// ring backend does not offer.
#[allow(
    deprecated,
    reason = "rustls deprecates the ring default provider for lacking post-quantum key exchange, \
              which this private-CA link does not need; ring keeps the build free of C and NASM"
)]
pub fn ring_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// A TLS acceptor presenting `cert`, TLS 1.2 and 1.3 on the ring provider, no client certificate.
pub fn acceptor(cert: Arc<ServerCert>) -> io::Result<TlsAcceptor> {
    let config = rustls::ServerConfig::builder_with_provider(ring_provider())
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .with_no_client_auth()
        .with_cert_resolver(cert);
    Ok(TlsAcceptor::from(Arc::new(config)))
}

/// Serve `listener` until the future is dropped; each connection runs on its own task.
pub async fn serve(
    listener: TcpListener,
    acceptor: TlsAcceptor,
    ctx: Arc<EnrollContext>,
) -> io::Result<()> {
    loop {
        let (stream, peer) = match listener.accept().await {
            Ok(conn) => conn,
            Err(e) => {
                tracing::warn!(error = %e, "enrollment accept failed");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let (acceptor, ctx) = (acceptor.clone(), Arc::clone(&ctx));
        tokio::spawn(async move {
            let _ = connection(stream, peer.ip(), acceptor, &ctx).await;
        });
    }
}

async fn connection(
    stream: TcpStream,
    peer: IpAddr,
    acceptor: TlsAcceptor,
    ctx: &EnrollContext,
) -> io::Result<()> {
    let mut tls = tokio::time::timeout(IO_TIMEOUT, acceptor.accept(stream))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "TLS handshake timed out"))??;
    let (status, body) = match tokio::time::timeout(IO_TIMEOUT, exchange(&mut tls, peer, ctx)).await
    {
        Ok(Ok(reply)) => reply,
        Ok(Err(_)) | Err(_) => error_reply(408, "request_timeout"),
    };
    if (400..500).contains(&status) && status != 429 {
        ctx.limiter.record(peer);
    }
    let head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        reason(status),
        body.len()
    );
    tls.write_all(head.as_bytes()).await?;
    tls.write_all(body.as_bytes()).await?;
    tls.shutdown().await
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        _ => "Internal Server Error",
    }
}

fn error_reply(status: u16, error: &str) -> (u16, String) {
    let body = serde_json::to_string(&ErrorReply { error }).unwrap_or_default();
    (status, body)
}

/// Read one request and answer it.
async fn exchange<S>(stream: &mut S, peer: IpAddr, ctx: &EnrollContext) -> io::Result<(u16, String)>
where
    S: tokio::io::AsyncRead + Unpin,
{
    let mut buffer = Vec::with_capacity(1024);
    let head_end = loop {
        if let Some(at) = find(&buffer, b"\r\n\r\n") {
            break at;
        }
        if buffer.len() > MAX_HEAD {
            return Ok(error_reply(400, "malformed_request"));
        }
        let mut chunk = [0_u8; 2048];
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Ok(error_reply(400, "malformed_request"));
        }
        buffer.extend_from_slice(&chunk[..read]);
    };
    let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split(' ');
    let (method, path) = (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    );
    if (method, path) != ("POST", "/v1/enroll") {
        return Ok(error_reply(404, "not_found"));
    }
    if ctx.limiter.blocked(peer) {
        return Ok(error_reply(429, "rate_limited"));
    }
    let length = lines.find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())
            .flatten()
    });
    let Some(length) = length else {
        return Ok(error_reply(400, "malformed_request"));
    };
    if length > MAX_BODY {
        return Ok(error_reply(413, "too_large"));
    }
    let mut body = buffer[head_end + 4..].to_vec();
    while body.len() < length {
        let mut chunk = [0_u8; 2048];
        let read = stream.read(&mut chunk).await?;
        if read == 0 {
            return Ok(error_reply(400, "malformed_request"));
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(length);
    let Ok(request) = serde_json::from_slice::<EnrollRequest>(&body) else {
        return Ok(error_reply(400, "malformed_request"));
    };
    Ok(enroll(ctx, peer, request).await)
}

async fn enroll(ctx: &EnrollContext, peer: IpAddr, request: EnrollRequest) -> (u16, String) {
    let service = Arc::clone(&ctx.service);
    let now = (ctx.clock)();
    let outcome = tokio::task::spawn_blocking(move || {
        service.enroll(&request.token, request.csr_pem.as_bytes(), now)
    })
    .await;
    match outcome {
        Ok(Ok(enrolled)) => {
            tracing::info!(daemon = %enrolled.daemon_id, "daemon enrolled");
            let ca = ctx.service.ca();
            let reply = EnrollReply {
                daemon_id: enrolled.daemon_id.as_str(),
                certificate_pem: &enrolled.certificate_pem,
                ca_pem: ca.ca_certificate(),
                ca_sha256: ca.fingerprint(),
                not_before: enrolled.not_before,
                not_after: enrolled.not_after,
            };
            (200, serde_json::to_string(&reply).unwrap_or_default())
        }
        Ok(Err(EnrollError::Refused(refusal))) => {
            tracing::warn!(refusal = %refusal, peer = %peer, "enrollment refused");
            error_reply(status_of(refusal), refusal.as_str())
        }
        Ok(Err(EnrollError::Failed(reason))) => {
            tracing::error!(reason = %reason, "enrollment failed");
            error_reply(500, "internal")
        }
        Err(error) => {
            tracing::error!(error = %error, "enrollment task failed");
            error_reply(500, "internal")
        }
    }
}

/// 400 for a bad CSR, 403 for a token that cannot be used, 409 for an id mismatch.
fn status_of(refusal: EnrollRefusal) -> u16 {
    match refusal {
        EnrollRefusal::MalformedCsr
        | EnrollRefusal::BadCsrSignature
        | EnrollRefusal::UnsupportedKey => 400,
        EnrollRefusal::UnknownToken
        | EnrollRefusal::TokenSpent
        | EnrollRefusal::TokenExpired
        | EnrollRefusal::TokenRevoked => 403,
        EnrollRefusal::IdMismatch => 409,
        // Link refusals: the enrollment endpoint never produces them.
        EnrollRefusal::CertExpired
        | EnrollRefusal::Revoked
        | EnrollRefusal::BadIdentity
        | EnrollRefusal::BadChain
        | EnrollRefusal::BadProof
        | EnrollRefusal::UnknownDaemon
        | EnrollRefusal::NotDue => 403,
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// What the orchestrator needs to serve enrollment, from its configuration.
#[derive(Debug, Clone)]
pub struct EnrollSettings {
    /// The data directory the CA lives under.
    pub data_dir: PathBuf,
    /// The host the server certificate names (from `--public-url`, else the listen address).
    pub host: String,
    /// How long issued certificates are valid.
    pub lifetime: CertLifetime,
    /// The orchestrator's public `https://` base URL (`--public-url`), when set: the `url` an
    /// Owner's create reply names. The enrollment URL never derives from it (see [`endpoints_of`]).
    pub public_url: Option<String>,
}

/// The URLs an Owner's create reply names (#1729 FR-019): `url` is the public URL when one is
/// set, else the address the listener bound; `enroll_url` always names the enrollment listener
/// itself (the certificate's host and the port bound), since only it serves `/v1/enroll`.
pub fn endpoints_of(settings: &EnrollSettings, bound: Option<SocketAddr>) -> Endpoints {
    let host = if settings.host.contains(':') {
        format!("[{}]", settings.host)
    } else {
        settings.host.clone()
    };
    let authority = match bound {
        Some(addr) => format!("{host}:{}", addr.port()),
        None => host,
    };
    let url = match (&settings.public_url, bound) {
        (Some(url), _) => url.trim_end_matches('/').to_owned(),
        (None, Some(addr)) => format!("https://{addr}"),
        (None, None) => format!("https://{}", settings.host),
    };
    Endpoints {
        enroll_url: format!("https://{authority}/v1/enroll"),
        url,
    }
}

/// The enrollment listener, bound and waiting for the store to open.
pub struct EnrollListener {
    listener: TcpListener,
    settings: EnrollSettings,
}

impl EnrollListener {
    /// Bind `addr`; a failure names the address.
    pub async fn bind(addr: SocketAddr, settings: EnrollSettings) -> io::Result<Self> {
        let listener = TcpListener::bind(addr).await.map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("cannot bind the enrollment listener on {addr}: {e}"),
            )
        })?;
        Ok(Self { listener, settings })
    }

    /// The address bound.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Load or create the CA, then serve enrollment against `handle` in the background, renewing
    /// the server certificate as it ages. Returns the service, for the link's certificate checks.
    pub async fn start(
        self,
        handle: Arc<StoreHandle>,
        tenant: TenantId,
    ) -> io::Result<Arc<EnrollmentService>> {
        let settings = self.settings.clone();
        let now = unix_now();
        let material = {
            let settings = settings.clone();
            tokio::task::spawn_blocking(move || {
                load_or_create(&settings.data_dir, &settings.host, settings.lifetime, now)
            })
            .await
            .map_err(io::Error::other)??
        };
        let cert = Arc::new(ServerCert::from_material(&material)?);
        let acceptor = acceptor(Arc::clone(&cert))?;
        let ca: Arc<dyn CertificateAuthority> = Arc::new(material.ca);
        let service = Arc::new(
            EnrollmentService::new(
                tenant.clone(),
                Arc::new(SqlAuthStore::new(Arc::clone(&handle), tenant.clone())),
                Arc::new(SqlAuditStore::new(handle, tenant)),
                ca,
                settings.lifetime,
            )
            .with_endpoints(endpoints_of(&settings, self.listener.local_addr().ok())),
        );
        let ctx = Arc::new(EnrollContext::new(Arc::clone(&service), Arc::new(unix_now)));
        tracing::info!(addr = ?self.listener.local_addr().ok(), "enrollment listener serving");
        tokio::spawn(async move {
            let _ = serve(self.listener, acceptor, ctx).await;
        });
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(REFRESH_EVERY).await;
                let settings = settings.clone();
                let reloaded = tokio::task::spawn_blocking(move || {
                    load_or_create(
                        &settings.data_dir,
                        &settings.host,
                        settings.lifetime,
                        unix_now(),
                    )
                })
                .await;
                match reloaded {
                    Ok(Ok(material)) => {
                        if let Err(e) = cert.replace(&material) {
                            tracing::warn!(error = %e, "enrollment server certificate not renewed");
                        }
                    }
                    Ok(Err(e)) => {
                        tracing::warn!(error = %e, "enrollment server certificate not renewed")
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "enrollment server certificate not renewed")
                    }
                }
            }
        });
        Ok(service)
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(host: &str, public_url: Option<&str>) -> EnrollSettings {
        EnrollSettings {
            data_dir: PathBuf::new(),
            host: host.to_owned(),
            lifetime: CertLifetime::default(),
            public_url: public_url.map(str::to_owned),
        }
    }

    #[test]
    fn a_public_url_names_the_enrollment_listener_port_not_the_public_path() {
        let bound: SocketAddr = "0.0.0.0:8443".parse().unwrap();
        let endpoints = endpoints_of(
            &settings("orch.example", Some("https://orch.example/base/")),
            Some(bound),
        );
        assert_eq!(endpoints.url, "https://orch.example/base");
        assert_eq!(endpoints.enroll_url, "https://orch.example:8443/v1/enroll");
    }

    #[test]
    fn without_a_public_url_both_urls_are_the_bound_address() {
        let bound: SocketAddr = "127.0.0.1:9000".parse().unwrap();
        let endpoints = endpoints_of(&settings("127.0.0.1", None), Some(bound));
        assert_eq!(endpoints.url, "https://127.0.0.1:9000");
        assert_eq!(endpoints.enroll_url, "https://127.0.0.1:9000/v1/enroll");
    }

    #[test]
    fn an_ipv6_host_is_bracketed_in_the_enrollment_url() {
        let bound: SocketAddr = "[::]:8443".parse().unwrap();
        let endpoints = endpoints_of(&settings("::1", None), Some(bound));
        assert_eq!(endpoints.enroll_url, "https://[::1]:8443/v1/enroll");
    }

    #[test]
    fn an_unbound_listener_names_the_host_alone() {
        let endpoints = endpoints_of(&settings("orch.example", None), None);
        assert_eq!(endpoints.enroll_url, "https://orch.example/v1/enroll");
    }
}
