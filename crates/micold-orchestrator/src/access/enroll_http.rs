//! The enrollment endpoint (#1729, FR-010, contracts/enroll-http.md): `POST /v1/enroll` over TLS on
//! its own listener. The server certificate is issued by the orchestrator CA; there is no client
//! certificate, because the daemon has none yet. Hand-written HTTP/1.1, one request per
//! connection, `Connection: close`, a 16 KiB body cap.
//!
//! `POST /v1/re-enroll` (#3064) is the way back in of a provisioned daemon whose certificate expired
//! while it was off: the expired certificate, a CSR for a fresh key, the time, and a signature of both by
//! the expired one's key; `EnrollmentService::readmit` decides. The same reply, caps and failure limit.
//!
//! A reply never echoes the token: an error carries one refusal name, a success the certificate
//! and the CA's public certificate. 10 failed requests from one address in a minute are answered
//! 429 until the oldest ages out.

use micold_daemon::fleet::carrier::tls_files::ring_provider;
use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use micold_core::access::ca::{CertLifetime, CertificateAuthority};
use micold_core::access::enroll::{
    Endpoints, EnrollError, EnrollRefusal, Enrolled, EnrollmentService, Readmission,
};
use micold_core::fleet::record::TenantId;
use micold_core::platform::protocol::routing::WireDaemonId;
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use serde::{Deserialize, Serialize};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;

use super::ca_files::{load_or_create, CaMaterial};
use crate::access::audit_store::SqlAuditStore;
use crate::access::auth_store::SqlAuthStore;
use crate::fleet::listener_api::ListenerApi;
use crate::platform::http_min;
use crate::platform::store::StoreHandle;

/// The longest request body accepted.
pub const MAX_BODY: usize = 16 * 1024;
/// Failed requests one address may make per [`FAILURE_WINDOW`] before it is answered 429.
pub const MAX_FAILURES: usize = 10;
/// The window of [`MAX_FAILURES`].
pub const FAILURE_WINDOW: Duration = Duration::from_secs(60);
/// Where a daemon asks to come back after its certificate expired (#3064).
const REENROLL_PATH: &str = micold_daemon::access::enroll::REENROLL_PATH;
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

#[derive(Deserialize)]
struct ReenrollRequest {
    certificate_pem: String,
    csr_pem: String,
    /// Unix seconds.
    signed_at: u64,
    /// Base64.
    signature: String,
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
    /// The listener's `/listener/v1` endpoint (#2689), set only when the listener is enabled.
    pub listener: ListenerSlot,
    /// Who may come back after an expiry (#3064); nobody until it is set.
    pub returning: ReturningSlot,
    limiter: FailureLimiter,
}

/// Where the `/listener/v1` endpoint is attached once its minter exists (#2689).
pub type ListenerSlot = Arc<std::sync::OnceLock<Arc<ListenerApi>>>;

/// Whether this orchestrator provisioned the daemon and wants it to run (#3064). It may block.
pub type Returning = dyn Fn(&str) -> bool + Send + Sync;
/// Where [`Returning`] is attached once the provisioned rows are there.
pub type ReturningSlot = Arc<std::sync::OnceLock<Arc<Returning>>>;

impl EnrollContext {
    /// A context over `service`, reading time from `clock`.
    pub fn new(service: Arc<EnrollmentService>, clock: Arc<dyn Fn() -> u64 + Send + Sync>) -> Self {
        Self {
            service,
            clock,
            listener: ListenerSlot::default(),
            returning: ReturningSlot::default(),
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
    micold_daemon::fleet::carrier::tls_files::certified_key(chain_pem, key_pem, "server")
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
    shutdown: crate::platform::shutdown::Shutdown,
) -> io::Result<()> {
    loop {
        // After the stop signal nothing new is accepted (#1742, FR-007); an exchange begun is a
        // short request and ends by itself.
        let (stream, peer) = tokio::select! {
            () = shutdown.token().cancelled() => return Ok(()),
            accepted = listener.accept() => match accepted {
                Ok(conn) => conn,
                Err(e) => {
                    tracing::warn!(error = %e, "enrollment accept failed");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            },
        };
        let (acceptor, ctx) = (acceptor.clone(), Arc::clone(&ctx));
        // Tracked: the drain waits for an exchange begun, so a one-time token redeemed is not
        // left without its certificate delivered or the pool closed under the write. Bounded by
        // `IO_TIMEOUT`.
        tokio::spawn(shutdown.tracker().track_future(async move {
            let _ = connection(stream, peer.ip(), acceptor, &ctx).await;
        }));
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
    http_min::write_reply(&mut tls, &http_min::Reply::json(status, body)).await
}

fn error_reply(status: u16, error: &str) -> (u16, String) {
    (status, http_min::error_body(error))
}

/// Read one request and answer it.
async fn exchange<S>(stream: &mut S, peer: IpAddr, ctx: &EnrollContext) -> io::Result<(u16, String)>
where
    S: tokio::io::AsyncRead + Unpin,
{
    let head = match http_min::read_head(stream).await? {
        Ok(head) => head,
        Err(_) => return Ok(error_reply(400, "malformed_request")),
    };
    if ListenerApi::owns(head.path()) {
        if let Some(api) = ctx.listener.get() {
            let body = if head.method == "POST" {
                match http_min::read_body(stream, &head, MAX_BODY).await? {
                    Ok(body) => body,
                    Err(http_min::Refused::TooLarge) => return Ok(error_reply(413, "too_large")),
                    Err(http_min::Refused::Malformed) => {
                        return Ok(error_reply(400, "malformed_request"))
                    }
                }
            } else {
                Vec::new()
            };
            let auth = head.header("authorization");
            return Ok(api.handle(&head.method, head.path(), auth, &body).await);
        }
    }
    let back = head.path() == REENROLL_PATH;
    if head.method != "POST" || !(back || head.path() == "/v1/enroll") {
        return Ok(error_reply(404, "not_found"));
    }
    if ctx.limiter.blocked(peer) {
        return Ok(error_reply(429, "rate_limited"));
    }
    let body = match http_min::read_body(stream, &head, MAX_BODY).await? {
        Ok(body) => body,
        Err(http_min::Refused::TooLarge) => return Ok(error_reply(413, "too_large")),
        Err(http_min::Refused::Malformed) => return Ok(error_reply(400, "malformed_request")),
    };
    let service = Arc::clone(&ctx.service);
    let now = (ctx.clock)();
    if back {
        let request = serde_json::from_slice::<ReenrollRequest>(&body).ok();
        let Some((request, signature)) = request.and_then(|request| {
            let signature = STANDARD.decode(&request.signature).ok()?;
            Some((request, signature))
        }) else {
            return Ok(error_reply(400, "malformed_request"));
        };
        let returning = ctx.returning.get().cloned();
        let readmit = move || {
            let request = Readmission {
                certificate_pem: &request.certificate_pem,
                csr_pem: &request.csr_pem,
                signed_at: request.signed_at,
                signature: &signature,
            };
            let returning = |id: &WireDaemonId| returning.is_some_and(|may| may(id.as_str()));
            service.readmit(request, returning, now)
        };
        return Ok(issue(ctx, peer, "daemon enrolled again after its expiry", readmit).await);
    }
    let Ok(request) = serde_json::from_slice::<EnrollRequest>(&body) else {
        return Ok(error_reply(400, "malformed_request"));
    };
    let enroll = move || service.enroll(&request.token, request.csr_pem.as_bytes(), now);
    Ok(issue(ctx, peer, "daemon enrolled", enroll).await)
}

/// Run `ask` on a blocking thread and answer with the certificate, logged as `done`, or why not.
async fn issue(
    ctx: &EnrollContext,
    peer: IpAddr,
    done: &'static str,
    ask: impl FnOnce() -> Result<Enrolled, EnrollError> + Send + 'static,
) -> (u16, String) {
    match tokio::task::spawn_blocking(ask).await {
        Ok(Ok(enrolled)) => {
            tracing::info!(daemon = %enrolled.daemon_id, "{done}");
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
        // Refusals of a return after an expiry (#3064), or of the link alone.
        EnrollRefusal::CertExpired
        | EnrollRefusal::Revoked
        | EnrollRefusal::BadIdentity
        | EnrollRefusal::BadChain
        | EnrollRefusal::BadProof
        | EnrollRefusal::UnknownDaemon
        | EnrollRefusal::NotDue
        | EnrollRefusal::NotExpired
        | EnrollRefusal::Superseded
        | EnrollRefusal::Stale
        | EnrollRefusal::NotProvisioned => 403,
    }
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
    listener_api: ListenerSlot,
    returning: ReturningSlot,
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
        Ok(Self {
            listener,
            settings,
            listener_api: ListenerSlot::default(),
            returning: ReturningSlot::default(),
        })
    }

    /// Where the `/listener/v1` endpoint is attached; unset, those paths are `404`.
    pub fn listener_slot(&self) -> ListenerSlot {
        Arc::clone(&self.listener_api)
    }

    /// Where it is attached who may come back after an expiry (#3064); unset, nobody may.
    pub fn returning_slot(&self) -> ReturningSlot {
        Arc::clone(&self.returning)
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
        shutdown: crate::platform::shutdown::Shutdown,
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
        let mut ctx = EnrollContext::new(Arc::clone(&service), Arc::new(unix_now));
        ctx.listener = Arc::clone(&self.listener_api);
        ctx.returning = Arc::clone(&self.returning);
        let ctx = Arc::new(ctx);
        tracing::info!(addr = ?self.listener.local_addr().ok(), "enrollment listener serving");
        tokio::spawn(async move {
            let _ = serve(self.listener, acceptor, ctx, shutdown).await;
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
